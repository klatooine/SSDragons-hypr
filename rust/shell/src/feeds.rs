//! What the shell listens to: Hyprland, the `drg` command, the sound and the
//! sensors. Each in its own thread, asleep while nothing happens.

use std::{
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::{
        fs::DirBuilderExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::Duration,
};

use iced::futures::{SinkExt, Stream, channel::mpsc::Sender, executor::block_on};
use drg_core::{
    settings::Prefs,
    agenda::{self, Agenda},
    camera::{self, Camera},
    apply::socket_path,
    battery::{self, Battery},
    details::{Details, Inspector},
    paths::Paths,
    settings::Place,
    system::{Reading, Sensor},
    weather::{self, Weather},
};
use serde::Deserialize;
use zbus::{blocking::{Connection, Proxy}, proxy::CacheProperties};

use crate::{
    bluetooth, netbird,
    power::{self, Power},
};

/// A thread whose findings reach the shell. If the shell closes, sending fails
/// and the thread ends.
pub(crate) fn worker<T: Send + 'static, F: FnOnce(&mut dyn FnMut(T) -> bool) + Send + 'static>(name: &'static str, job: F) -> impl Stream<Item = T> + use<T, F> {
    iced::stream::channel(32, async move |mut tx: Sender<T>| {
        let _ = thread::Builder::new().name(name.to_owned()).spawn(move || job(&mut |t| block_on(tx.send(t)).is_ok()));
    })
}

/// To ask a program one thing. The usual way asks for everything it has and signs up to
/// its changes first, which is a lot of coming and going for something seen every two seconds.
pub(crate) fn quick<'a>(bus: &Connection, who: &'a str, path: &'a str, interface: &'a str) -> zbus::Result<Proxy<'a>> {
    zbus::blocking::proxy::Builder::new(bus).destination(who)?.path(path)?.interface(interface)?.cache_properties(CacheProperties::No).build()
}

/// Something that takes a while, in its own thread. The bar does not wait for it.
pub async fn job<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = iced::futures::channel::oneshot::channel();
    thread::spawn(move || tx.send(work()));
    rx.await.ok()
}

/// The same for many things, a few at once, each one as soon as it is ready.
pub fn spread<A: Send + 'static, T: Send + 'static>(all: Vec<A>, work: fn(A) -> Option<T>) -> impl Stream<Item = T> {
    /// Enough to be quick, and there are processors left to draw with.
    const HANDS: usize = 3;
    let (tx, rx) = iced::futures::channel::mpsc::unbounded();
    let hands = HANDS.min(all.len());
    let left = Arc::new(Mutex::new(all.into_iter()));
    for _ in 0..hands {
        let (tx, left) = (tx.clone(), left.clone());
        thread::spawn(move || {
            loop {
                let next = left.lock().unwrap_or_else(PoisonError::into_inner).next();
                let Some(a) = next else { return };
                if let Some(t) = work(a) && tx.unbounded_send(t).is_err() {
                    return;
                }
            }
        });
    }
    rx
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Workspaces {
    pub active: i64,
    pub occupied: Vec<i64>,
    /// The one of a fixed monitor (hypr/fixed.lua) that shares a screen with the numbered
    /// ones, because its own is unplugged, and whether it is in view.
    pub guests: Vec<(String, bool)>,
}

/// Only the numbered ones have an `id`.
#[derive(Deserialize)]
struct Slot {
    id: Option<i64>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    monitor: String,
    #[serde(default)]
    windows: u32,
}

#[derive(Deserialize)]
struct Monitor {
    focused: bool,
    #[serde(rename = "activeWorkspace")]
    workspace: Slot,
}

pub(crate) fn hyprland() -> Option<PathBuf> {
    let base = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
    Some(base.join("hypr").join(env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?))
}

pub(crate) fn ask(dir: &Path, what: &str) -> Option<String> {
    let mut s = UnixStream::connect(dir.join(".socket.sock")).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    s.write_all(what.as_bytes()).ok()?;
    let mut r = String::new();
    s.take(4 << 20).read_to_string(&mut r).ok()?;
    Some(r)
}

fn workspaces(dir: &Path) -> Option<Workspaces> {
    let monitors: Vec<Monitor> = serde_json::from_str(&ask(dir, "j/monitors")?).ok()?;
    let slots: Vec<Slot> = serde_json::from_str(&ask(dir, "j/workspaces")?).ok()?;
    sort_out(&monitors, &slots)
}

fn sort_out(monitors: &[Monitor], slots: &[Slot]) -> Option<Workspaces> {
    let numbered = |s: &Slot| s.id.filter(|id| *id > 0);
    // From a fixed monitor, the bar still shows where the other one is.
    let focused = monitors.iter().find(|p| p.focused).or(monitors.first())?;
    let active = numbered(&focused.workspace).or_else(|| monitors.iter().find_map(|m| numbered(&m.workspace))).unwrap_or(0);
    let mut occupied: Vec<i64> = slots.iter().filter_map(numbered).collect();
    occupied.sort_unstable();
    let guests = slots
        .iter()
        .filter(|s| is_fixed(&s.name) && slots.iter().any(|o| numbered(o).is_some() && o.monitor == s.monitor))
        .map(|s| (s.name.clone(), monitors.iter().any(|m| m.workspace.name == s.name), s.windows))
        .filter(|(_, in_view, windows)| *in_view || *windows > 0)
        .map(|(name, in_view, _)| (name, in_view))
        .collect();
    Some(Workspaces { active, occupied, guests })
}

/// Named by hypr/fixed.lua, with nothing that means something else to Hyprland.
pub(crate) fn is_fixed(name: &str) -> bool {
    name.starts_with("fixed-") && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub fn from_hyprland() -> impl Stream<Item = Workspaces> {
    worker("hyprland", |emit| {
        let Some(dir) = hyprland() else { return };
        let mut before = Workspaces::default();
        // If Hyprland restarts, it hooks up again.
        loop {
            if let Ok(s) = UnixStream::connect(dir.join(".socket2.sock")) {
                let mut events = BufReader::new(s).lines().map_while(Result::ok);
                loop {
                    if let Some(e) = workspaces(&dir).filter(|e| *e != before) {
                        before = e.clone();
                        if !emit(e) {
                            return;
                        }
                    }
                    let matters = |l: &String| ["workspace", "focusedmon", "createworkspace", "destroyworkspace", "moveworkspace"].iter().any(|p| l.starts_with(p));
                    if events.find(matters).is_none() {
                        break;
                    }
                }
            }
            thread::sleep(Duration::from_secs(2));
        }
    })
}

/// Goes to a workspace, `3` or `name:fixed-DP-1`, without running any program.
pub fn go_to(workspace: String) {
    if let Some(c) = hyprland() {
        thread::spawn(move || ask(&c, &format!("dispatch hl.dsp.focus({{ workspace = \"{workspace}\" }})")));
    }
}

/// Commands from `drg panel …` and `drg apply`.
pub fn from_socket(who: &'static str) -> impl Stream<Item = String> {
    worker("orders", move |emit| {
        let Ok(path) = socket_path(who) else { return };
        if let Some(dir) = path.parent() {
            let _ = fs::DirBuilder::new().recursive(true).mode(0o700).create(dir);
        }
        let _ = fs::remove_file(&path);
        let Ok(incoming) = UnixListener::bind(&path) else { return };
        for s in incoming.incoming().flatten() {
            let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
            let mut line = String::new();
            if BufReader::new(s.take(300)).read_line(&mut line).is_ok() && !line.trim().is_empty() && !emit(line.trim().to_owned()) {
                return;
            }
        }
    })
}

/// What hypr/switcher.lua says of Alt + Tab: which one it is on, from 0, and the windows by
/// their name. `None`: it is over.
pub type Switching = Option<(usize, Vec<String>)>;

fn switching(event: &str) -> Option<Switching> {
    // With the configuration read again, whatever it was in the middle of is lost.
    if event.starts_with("configreloaded>>") {
        return Some(None);
    }
    let what = event.strip_prefix("custom>>drg-switch ")?;
    if what == "end" {
        return Some(None);
    }
    let (at, ids) = what.split_once(' ')?;
    let ids: Vec<String> = ids.split(',').map(str::to_owned).collect();
    let at = at.parse::<usize>().ok()?.checked_sub(1).filter(|n| *n < ids.len())?;
    Some(Some((at, ids)))
}

pub fn from_switcher() -> impl Stream<Item = Switching> {
    worker("switcher", |emit| {
        let Some(dir) = hyprland() else { return };
        loop {
            if let Ok(s) = UnixStream::connect(dir.join(".socket2.sock")) {
                for s in BufReader::new(s).lines().map_while(Result::ok).filter_map(|l| switching(&l)) {
                    if !emit(s) {
                        return;
                    }
                }
            }
            thread::sleep(Duration::from_secs(2));
        }
    })
}

/// A level, from 0 to 1, and whether it is muted.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Level {
    pub volume: f32,
    pub muted: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sound {
    pub output: Level,
    /// `None`: there is no microphone.
    pub input: Option<Level>,
}

pub const OUTPUT: &str = "@DEFAULT_AUDIO_SINK@";
pub const INPUT: &str = "@DEFAULT_AUDIO_SOURCE@";

fn level(which: &str) -> Option<Level> {
    let r = Command::new("wpctl").args(["get-volume", which]).stderr(Stdio::null()).output().ok()?;
    parse_volume(&String::from_utf8_lossy(&r.stdout))
}

fn sound() -> Option<Sound> {
    Some(Sound { output: level(OUTPUT)?, input: level(INPUT) })
}

fn parse_volume(s: &str) -> Option<Level> {
    let rest = s.trim().strip_prefix("Volume:")?;
    Some(Level { volume: rest.split_whitespace().next()?.parse().ok()?, muted: rest.contains("[MUTED]") })
}

/// Programs that start and stop playing are no news: asking takes two other programs.
fn is_about_volume(event: &str) -> bool {
    [" on sink #", " on source #", " on server"].iter().any(|w| event.contains(w))
}

pub fn from_audio() -> impl Stream<Item = Sound> {
    worker("sound", |emit| {
        let mut before = None;
        loop {
            let child = Command::new("pactl").arg("subscribe").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
            let Ok(mut child) = child else { return };
            let mut lines = BufReader::new(child.stdout.take().expect("it was asked for")).lines().map_while(Result::ok);
            loop {
                if let Some(s) = sound().filter(|s| before != Some(*s)) {
                    before = Some(s);
                    if !emit(s) {
                        let _ = child.kill();
                        let _ = child.wait();
                        return;
                    }
                }
                if !lines.any(|l| is_about_volume(&l)) {
                    break;
                }
            }
            let _ = child.wait();
            thread::sleep(Duration::from_secs(3));
        }
    })
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Pulse {
    pub reading: Reading,
    pub network: Network,
    /// There is a Wi-Fi card, connected or not.
    pub wifi: bool,
    /// Whether they are on. `None`: there is none.
    pub bluetooth: Option<bool>,
    pub netbird: Option<bool>,
    pub battery: Option<(u8, bool)>,
    pub power: Option<Power>,
    /// Battery of the headset, if ssct is installed and it is on.
    pub headset: Option<(u8, bool)>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Network {
    #[default]
    Nothing,
    Wired,
    Wifi,
}

fn network() -> Network {
    let mut r = Network::Nothing;
    for e in fs::read_dir("/sys/class/net").into_iter().flatten().flatten() {
        let c = e.path();
        // Real cards only: virtual ones have no "device".
        if !c.join("device").exists() || fs::read_to_string(c.join("operstate")).is_ok_and(|s| s.trim() != "up") {
            continue;
        }
        if !c.join("wireless").exists() {
            return Network::Wired;
        }
        r = Network::Wifi;
    }
    r
}

fn battery() -> Option<(u8, bool)> {
    fs::read_dir("/sys/class/power_supply").ok()?.flatten().find_map(|e| {
        let read_attr = |f: &str| fs::read_to_string(e.path().join(f)).ok().map(|s| s.trim().to_owned());
        // Mice and headsets have batteries too, but not the computer's.
        if read_attr("type")? != "Battery" || read_attr("scope").is_some_and(|s| s == "Device") {
            return None;
        }
        Some((read_attr("capacity")?.parse().ok()?, read_attr("status")? != "Discharging"))
    })
}

#[derive(Deserialize)]
struct Headset {
    online: bool,
    charging: bool,
    battery: Option<u8>,
}

fn headset() -> Option<(u8, bool)> {
    let r = Command::new("ssct").args(["status", "--json"]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    let c: Headset = serde_json::from_slice(&r.stdout).ok()?;
    c.battery.filter(|_| c.online).map(|b| (b.min(100), c.charging))
}

pub fn from_sensors() -> impl Stream<Item = Pulse> {
    worker("sensors", |emit| {
        let other_watts = Paths::from_env().and_then(|r| Prefs::load(&r)).unwrap_or_default().other_watts;
        let mut sensor = Sensor::new(other_watts);
        sensor.read_now();
        thread::sleep(Duration::from_millis(400));
        let (mut cycle, mut headset_now) = (0u32, None);
        let bus = zbus::blocking::Connection::system().ok();
        loop {
            if cycle % 30 == 0 {
                headset_now = headset();
            }
            cycle = cycle.wrapping_add(1);
            let pulse = Pulse {
                reading: sensor.read_now(),
                network: network(),
                wifi: fs::read_dir("/sys/class/net").into_iter().flatten().flatten().any(|c| c.path().join("wireless").exists()),
                bluetooth: bus.as_ref().filter(|_| Path::new("/sys/class/bluetooth").exists()).and_then(bluetooth::is_on),
                netbird: netbird::is_on(),
                battery: battery(),
                power: bus.as_ref().and_then(power::read),
                headset: headset_now,
            };
            if !emit(pulse) {
                return;
            }
            thread::sleep(Duration::from_secs(2));
        }
    })
}

/// The weather there, every half an hour. Without a connection, the last one while it is
/// still worth something.
pub fn from_weather(place: Place) -> impl Stream<Item = Option<Weather>> {
    worker("weather", move |emit| {
        let Ok(paths) = Paths::from_env() else { return };
        if !emit(weather::saved(&paths, &place)) {
            return;
        }
        loop {
            let new = weather::fetch(&paths, &place);
            let wait = if new.is_ok() { 1800 } else { 120 };
            if !emit(new.ok().or_else(|| weather::saved(&paths, &place))) {
                return;
            }
            thread::sleep(Duration::from_secs(wait));
        }
    })
}

/// The calendars of Thunderbird, whenever they change.
pub fn from_agenda() -> impl Stream<Item = Arc<Agenda>> {
    worker("agenda", |emit| {
        let Ok(paths) = Paths::from_env() else { return };
        let mut before = Vec::new();
        loop {
            let now = agenda::stamp();
            if now != before {
                if let Err(e) = agenda::keep_copies() {
                    eprintln!("Thunderbird: {e}");
                }
                match agenda::read(&paths.state) {
                    Ok(a) => {
                        if !emit(Arc::new(a)) {
                            return;
                        }
                    }
                    // Half written, perhaps: the next change will tell.
                    Err(e) => eprintln!("Thunderbird: {e}"),
                }
                before = now;
            }
            thread::sleep(Duration::from_secs(20));
        }
    })
}

/// The camera, its switch and who has it open. `None`: there is none.
pub fn from_camera() -> impl Stream<Item = Option<Camera>> {
    worker("camera", |emit| {
        let mut before = None;
        loop {
            let now = camera::look();
            if now != before {
                before.clone_from(&now);
                if !emit(now) {
                    return;
                }
            }
            thread::sleep(Duration::from_secs(2));
        }
    })
}

/// Everything about the computer, while the system panel is open.
pub fn from_details() -> impl Stream<Item = Details> {
    worker("details", |emit| {
        let mut inspector = Inspector::new();
        inspector.look();
        // The first figures come soon; they compare two readings.
        thread::sleep(Duration::from_millis(350));
        while emit(inspector.look()) {
            thread::sleep(Duration::from_secs(2));
        }
    })
}

/// The battery in detail, while its panel is open.
pub fn from_battery() -> impl Stream<Item = Option<Battery>> {
    worker("battery", |emit| {
        while emit(battery::read()) {
            thread::sleep(Duration::from_secs(3));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{Level, Monitor, Slot, Workspaces, is_about_volume, parse_volume, sort_out, spread};

    fn seen(monitors: &str, slots: &str) -> Workspaces {
        let monitors: Vec<Monitor> = serde_json::from_str(monitors).unwrap();
        let slots: Vec<Slot> = serde_json::from_str(slots).unwrap();
        sort_out(&monitors, &slots).unwrap()
    }

    #[test]
    fn alt_tab() {
        let on = |at: usize, ids: &[&str]| Some(Some((at, ids.iter().map(|i| (*i).to_owned()).collect())));
        assert_eq!(super::switching("custom>>drg-switch 2 1800,1801"), on(1, &["1800", "1801"]));
        assert_eq!((super::switching("custom>>drg-switch end"), super::switching("configreloaded>>")), (Some(None), Some(None)));
        for other in ["custom>>other", "custom>>drg-switch 3 1800,1801", "custom>>drg-switch 0 1800", "workspace>>2"] {
            assert_eq!(super::switching(other), None, "{other}");
        }
    }

    #[test]
    fn workspaces_with_a_fixed_monitor() {
        // Hyprland gives no id to the ones with a name, the hidden ones included.
        let slots = r#"[{"id":3,"name":"3","monitor":"DP-1","windows":1},{"name":"special:mail","monitor":"DP-1","windows":1},{"name":"fixed-DP-2","monitor":"DP-2","windows":2},{"id":1,"name":"1","monitor":"DP-1","windows":4}]"#;
        let both = r#"[{"name":"DP-1","focused":false,"activeWorkspace":{"id":3,"name":"3"}},{"name":"DP-2","focused":true,"activeWorkspace":{"name":"fixed-DP-2"}}]"#;
        assert_eq!(seen(both, slots), Workspaces { active: 3, occupied: vec![1, 3], guests: vec![] });

        // Unplugged: its windows wait on the other one.
        let slots = slots.replace(r#""monitor":"DP-2""#, r#""monitor":"DP-1""#);
        let away = r#"[{"name":"DP-1","focused":true,"activeWorkspace":{"id":3,"name":"3"}}]"#;
        assert_eq!(seen(away, &slots), Workspaces { active: 3, occupied: vec![1, 3], guests: vec![("fixed-DP-2".into(), false)] });
        let visiting = r#"[{"name":"DP-1","focused":true,"activeWorkspace":{"name":"fixed-DP-2"}}]"#;
        assert_eq!(seen(visiting, &slots), Workspaces { active: 0, occupied: vec![1, 3], guests: vec![("fixed-DP-2".into(), true)] });
    }

    #[test]
    fn everything_arrives() {
        use iced::futures::StreamExt;
        let mut all: Vec<u32> = iced::futures::executor::block_on(spread((0..50).collect(), |n| (n % 5 != 0).then_some(n)).collect());
        all.sort_unstable();
        assert_eq!(all, (0..50).filter(|n| n % 5 != 0).collect::<Vec<_>>());
        assert_eq!(iced::futures::executor::block_on(spread(Vec::<u32>::new(), Some).count()), 0);
    }

    #[test]
    fn sound_that_matters() {
        assert!(is_about_volume("Event 'change' on sink #52") && is_about_volume("Event 'new' on source #3") && is_about_volume("Event 'change' on server"));
        assert!(!is_about_volume("Event 'new' on sink-input #80") && !is_about_volume("Event 'change' on source-output #81") && !is_about_volume("Event 'new' on client #9"));
    }

    #[test]
    fn volume() {
        assert_eq!(parse_volume("Volume: 0.46\n"), Some(Level { volume: 0.46, muted: false }));
        assert_eq!(parse_volume("Volume: 1.00 [MUTED]\n"), Some(Level { volume: 1.0, muted: true }));
        assert_eq!(parse_volume("error"), None);
    }
}

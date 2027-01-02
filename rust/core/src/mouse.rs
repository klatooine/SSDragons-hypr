//! The battery of any wireless mouse, from the kernel, and the DPI and the polling rate of those
//! with a file in devices/mice, asked of the mouse itself in its language.
//!
//! Nothing stays open. An open `hidraw` gets each movement, up to 8000 a second, so it is only
//! for the milliseconds that a question takes.

mod hidpp20;

use std::{
    fmt, fs,
    fs::{File, OpenOptions},
    io::{ErrorKind, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::OFlags,
};
use serde::Deserialize;

use crate::{
    Failure, Res,
    devices::{self, Id},
    paths::Paths,
    settings::Prefs,
    system::{children, integer, text},
};

/// How long a mouse has to answer. Awake, it takes one or two milliseconds.
const PATIENCE: Duration = Duration::from_millis(400);
/// The polling rates there are, in hertz.
pub const RATES: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
/// The DPI that the settings accept. Each mouse says which ones it has.
pub const DPI: std::ops::RangeInclusive<u16> = 50..=60_000;

// ── The battery ──

/// That of a mouse that is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Charge {
    pub percent: u8,
    pub charging: bool,
}

/// Of any brand: Linux knows it for whoever speaks its language.
pub fn battery() -> Option<Charge> {
    battery_at(Path::new("/"))
}

fn battery_at(root: &Path) -> Option<Charge> {
    children(&root.join("sys/class/power_supply")).iter().find_map(|d| {
        let word = |f: &str| text(&d.join(f));
        // Off or out of reach, what it says is old.
        if word("scope")? != "Device" || word("online").is_some_and(|o| o == "0") || !is_mouse(&d.join("device")) {
            return None;
        }
        let percent = integer(&d.join("capacity"))?.min(100) as u8;
        Some(Charge { percent, charging: word("status").is_some_and(|s| s == "Charging" || s == "Full") })
    })
}

/// It moves sideways and up and down, which keyboards and headsets do not.
fn is_mouse(device: &Path) -> bool {
    children(&device.join("input")).iter().any(|i| {
        let axes = text(&i.join("capabilities/rel")).unwrap_or_default();
        axes.rsplit(' ').next().and_then(|w| u64::from_str_radix(w, 16).ok()).is_some_and(|bits| bits & 3 == 3)
    })
}

// ── Which ones there are ──

/// A language that mice speak. To add one: a file in this folder with these functions, and its
/// name in `PROTOCOLS`.
pub struct Protocol {
    /// In the files of the mice.
    pub name: &'static str,
    /// Whether that part of the mouse answers, by its HID descriptor.
    speaks: fn(&[u8]) -> bool,
    /// What the keyboards also talk through, which is never opened.
    is_receiver: fn(Id) -> bool,
    /// How it is now, and what it has to choose from. The DPI, only if its file says them.
    look: fn(&mut dyn Wire, bool, Option<&Steps>) -> Answer<Seen>,
    /// Until it is switched off. Never in its memory.
    put: fn(&mut dyn Wire, bool, Choice) -> Answer<()>,
    /// Back to how it is on its own.
    let_go: fn(&mut dyn Wire) -> Answer<()>,
    /// For one without a file yet. It only asks.
    report: fn(&mut dyn Wire, Id) -> Answer<Report>,
    /// A mouse that says what another one said in a report, for the tests.
    #[cfg(test)]
    replay: fn(&str) -> Option<Box<dyn Wire>>,
}

const PROTOCOLS: [&Protocol; 1] = [&hidpp20::HIDPP20];

/// A file of devices/mice.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    /// The name of its file, and how the settings call it.
    #[serde(skip)]
    pub id: String,
    pub name: String,
    pub protocol: String,
    /// Its numbers through the receiver and with the cable.
    wireless: Option<Id>,
    cable: Option<Id>,
    buttons: String,
    /// Somebody has tried it with the real one.
    #[serde(default)]
    pub tested: bool,
    /// For those that do not say theirs.
    dpi: Option<Steps>,
}

impl Model {
    fn protocol(&self) -> Option<&'static Protocol> {
        PROTOCOLS.into_iter().find(|p| p.name == self.protocol)
    }

    pub fn ids(&self) -> impl Iterator<Item = Id> {
        self.wireless.into_iter().chain(self.cable)
    }

    fn check(&self) -> Result<(), String> {
        let Some(p) = self.protocol() else {
            return Err(format!("protocol: the ones there are: {}.", PROTOCOLS.map(|p| p.name).join(", ")));
        };
        if self.ids().next().is_none() {
            return Err("it needs \"wireless\", \"cable\" or both.".into());
        }
        if let Some(id) = self.ids().find(|id| (p.is_receiver)(*id)) {
            return Err(format!("{id} is a receiver, and keyboards write through it. It has to be the number of the mouse."));
        }
        // What drg chooses takes the place of the profile kept in the mouse, and in the others
        // that is where their buttons are.
        if self.buttons != "usual" {
            return Err("only mice with the usual buttons, buttons = \"usual\", because the others would lose what theirs do.".into());
        }
        Ok(())
    }

    /// From the text of its file.
    pub fn parse(id: &str, text: &str) -> Res<Self> {
        let m: Self = toml::from_str(text).map_err(|e| Failure(format!("{id}: {e}")))?;
        m.check().map_err(|e| Failure(format!("{id}: {e}")))?;
        Ok(Self { id: id.to_owned(), ..m })
    }
}

/// Those that have a file, and what is wrong with the files that are.
pub fn models(paths: &Paths) -> (Vec<Model>, Vec<Failure>) {
    devices::all(paths, "mice", Model::parse)
}

fn known(paths: &Paths) -> Vec<Model> {
    let (all, wrong) = models(paths);
    for e in wrong {
        eprintln!("{e}");
    }
    all
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Mouse<'a> {
    model: &'a Model,
    wireless: bool,
    node: PathBuf,
}

/// The numbers of what is behind a `hidraw`, and its descriptor.
fn hidraw(d: &Path) -> Option<(Id, Vec<u8>)> {
    let about = text(&d.join("device/uevent"))?;
    // `HID_ID=0003:0000046D:000040A9`
    let mut id = about.lines().find_map(|l| l.strip_prefix("HID_ID="))?.split(':').skip(1).map(|n| u32::from_str_radix(n, 16).ok().and_then(|n| u16::try_from(n).ok()));
    let id = Id { maker: id.next()??, product: id.next()?? };
    Some((id, fs::read(d.join("device/report_descriptor")).ok()?))
}

fn find(models: &[Model]) -> Vec<Mouse<'_>> {
    find_at(Path::new("/"), models)
}

fn find_at<'a>(root: &Path, models: &'a [Model]) -> Vec<Mouse<'a>> {
    let mut all: Vec<Mouse<'_>> = children(&root.join("sys/class/hidraw")).iter().filter_map(|d| {
        let (id, descriptor) = hidraw(d)?;
        let model = models.iter().find(|m| m.ids().any(|i| i == id))?;
        (model.protocol()?.speaks)(&descriptor).then(|| Mouse { model, wireless: model.wireless == Some(id), node: root.join("dev").join(d.file_name().unwrap_or_default()) })
    }).collect();
    // With the cable in, the receiver goes on saying that it is there, but it does not answer.
    all.sort_by_key(|m| m.wireless);
    all
}

// ── Talking to them ──

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Asleep, off or too far.
    Away,
    /// Without the rule of udev, only root can talk to it.
    NotAllowed,
    /// It says no, or something that makes no sense.
    Refused,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Away => "The mouse does not answer. Move it, so that it wakes up, and try again.",
            Self::NotAllowed => "There is no permission to talk to the mouse. \"drg update\" gives it.",
            Self::Refused => "The mouse did not accept it.",
        })
    }
}

impl From<Problem> for Failure {
    fn from(p: Problem) -> Self {
        Self(p.to_string())
    }
}

type Answer<T> = Result<T, Problem>;

/// What carries the messages: the mouse or, in the tests, one made up.
pub trait Wire {
    fn send(&mut self, message: &[u8]) -> Answer<()>;
    /// The next message, whatever it is, and how much there is of it.
    fn next(&mut self, message: &mut [u8; 64], until: Instant) -> Answer<usize>;
}

fn lost(e: &std::io::Error) -> Problem {
    if e.kind() == ErrorKind::PermissionDenied { Problem::NotAllowed } else { Problem::Away }
}

impl Wire for File {
    fn send(&mut self, message: &[u8]) -> Answer<()> {
        self.write_all(message).map_err(|e| lost(&e))
    }

    fn next(&mut self, message: &mut [u8; 64], until: Instant) -> Answer<usize> {
        loop {
            match self.read(message) {
                Ok(n) if n > 0 => return Ok(n),
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                _ => return Err(Problem::Away),
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Problem::Away);
            }
            let left = Timespec::try_from(left).map_err(|_| Problem::Away)?;
            let _ = poll(&mut [PollFd::new(self, PollFlags::IN)], Some(&left));
        }
    }
}

/// What is chosen for a mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub dpi: u16,
    /// In hertz.
    pub rate: u16,
}

/// How a mouse is, and how it could be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub now: Choice,
    /// The profile kept inside decides, not the computer.
    pub by_itself: bool,
    pub dpis: Steps,
    /// From the slowest one. Those of the Superlight 2 depend on its receiver and its cable.
    pub rates: Vec<u16>,
}

/// The DPI a mouse has: from one to another, in steps of so many.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Steps(Vec<(u16, u16, u16)>);

impl Steps {
    /// Figures of two bytes, until a zero. One that begins with three ones is not a DPI but
    /// the step from the one before to the one after.
    fn parse(bytes: &[u8]) -> Self {
        let mut all: Vec<(u16, u16, u16)> = Vec::new();
        let mut numbers = bytes.as_chunks::<2>().0.iter().map(|b| u16::from_be_bytes(*b)).take_while(|n| *n != 0);
        while let Some(n) = numbers.next() {
            if n >> 13 != 7 {
                all.push((n, n, 1));
            } else if let (Some(&(_, from, _)), Some(to)) = (all.last(), numbers.next()) && to > from {
                all.push((from, to, (n & 0x1fff).max(1)));
            }
        }
        Self(all)
    }

    /// The closest one that it has.
    pub fn nearest(&self, dpi: u16) -> Option<u16> {
        let near = |&(from, to, step): &(u16, u16, u16)| {
            let n = dpi.clamp(from, to) - from;
            // Half a step up, without going past the end.
            from + ((n + step / 2).min(to - from) / step) * step
        };
        self.0.iter().map(near).min_by_key(|n| n.abs_diff(dpi))
    }

    /// The lowest and the highest.
    pub fn ends(&self) -> Option<(u16, u16)> {
        Some((self.0.iter().map(|s| s.0).min()?, self.0.iter().map(|s| s.1).max()?))
    }
}

/// `100-12000/50`: from, to and the step. Several, with commas.
impl TryFrom<String> for Steps {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let one = |t: &str| {
            let (ends, step) = t.trim().split_once('/')?;
            let (from, to) = ends.split_once('-')?;
            let all = (from.parse().ok()?, to.parse().ok()?, step.parse().ok()?);
            (all.0 > 0 && all.0 < all.1 && all.2 > 0).then_some(all)
        };
        text.split(',').map(one).collect::<Option<_>>().map(Self).ok_or_else(|| format!("\"{text}\" has to look like \"100-12000/50\": from, to and the step."))
    }
}

/// One at a time: two at once would get in each other's way.
fn open<T>(node: &Path, job: impl FnOnce(&mut dyn Wire) -> Answer<T>) -> Answer<T> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut file = OpenOptions::new().read(true).write(true).custom_flags(OFlags::NONBLOCK.bits() as i32).open(node).map_err(|e| lost(&e))?;
    job(&mut file)
}

/// The first one that answers or, if none does, the first one. `None`: there is none of these.
pub fn look(paths: &Paths) -> Option<(Model, Answer<Seen>)> {
    let models = known(paths);
    let mut first = None;
    for m in find(&models) {
        let Some(p) = m.model.protocol() else { continue };
        let seen = open(&m.node, |w| (p.look)(w, m.wireless, m.model.dpi.as_ref()));
        let is_good = seen.is_ok();
        let this = (m.model.clone(), seen);
        if is_good {
            return Some(this);
        }
        first = first.or(Some(this));
    }
    first
}

/// Leaves it that way until it is switched off. `None`: as the profile kept inside says.
pub fn put(model: &Model, want: Option<Choice>) -> Answer<()> {
    let p = model.protocol().ok_or(Problem::Refused)?;
    let mut how = Err(Problem::Away);
    for m in find(std::slice::from_ref(model)) {
        how = open(&m.node, |w| match want {
            Some(c) => (p.put)(w, m.wireless, c),
            None => (p.let_go)(w),
        });
        if how.is_ok() {
            break;
        }
    }
    how
}

/// What is chosen for a mouse now. Those of a game, only while there is one.
pub fn wanted(prefs: &Prefs, id: &str, game: bool) -> Option<Choice> {
    prefs.game_mice.get(id).filter(|_| game).or_else(|| prefs.mice.get(id)).copied()
}

/// Whether the values of a game are the ones in the mouse.
pub fn is_playing(prefs: &Prefs, id: &str, game: bool) -> bool {
    game && prefs.game_mice.contains_key(id)
}

/// The values for when there is no game, and whether the profile of the mouse decides them.
pub fn without_game(prefs: &Prefs, id: &str, seen: &Seen, game: bool) -> (Choice, bool) {
    let playing = is_playing(prefs, id, game);
    match prefs.mice.get(id) {
        Some(c) if playing => (*c, false),
        kept => (seen.now, kept.is_none() && (seen.by_itself || playing)),
    }
}

fn here(paths: &Paths, job: impl Fn(&Model) -> Option<Answer<()>>) -> Answer<()> {
    let models = known(paths);
    let mut here: Vec<&Model> = find(&models).iter().map(|m| m.model).collect();
    here.dedup();
    here.into_iter().filter_map(job).fold(Ok(()), Result::and)
}

/// What was chosen for the ones that are here. The mouse forgets it each time it rests.
pub fn put_chosen(paths: &Paths, prefs: &Prefs, game: bool) -> Answer<()> {
    if prefs.mice.is_empty() && !(game && !prefs.game_mice.is_empty()) {
        return Ok(());
    }
    here(paths, |m| Some(put(m, Some(wanted(prefs, &m.id, game)?))))
}

/// A game begins or ends. One that is asleep gets it when it wakes up.
pub fn game(paths: &Paths, prefs: &Prefs, on: bool) -> Answer<()> {
    if prefs.game_mice.is_empty() {
        return Ok(());
    }
    here(paths, |m| prefs.game_mice.contains_key(&m.id).then(|| put(m, wanted(prefs, &m.id, on))))
}

// ── To add one ──

/// What a mouse says of itself, for its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub protocol: String,
    pub name: String,
    pub wireless: Option<Id>,
    pub cable: Option<Id>,
    /// 0: it does not say.
    pub buttons: u8,
    /// It also said its DPI and its polling rate.
    pub seen: bool,
    /// Each question with its answer.
    pub answers: String,
}

impl Report {
    /// For the name of the file.
    pub fn id(&self) -> String {
        let words: Vec<String> = self.name.to_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty() && *w != "logitech").map(str::to_owned).collect();
        if words.is_empty() { "mouse".to_owned() } else { words.join("-") }
    }

    pub fn toml(&self) -> String {
        let mut r = format!("name = {}\nprotocol = \"{}\"\n", toml::Value::from(self.name.as_str()), self.protocol);
        for (key, id) in [("wireless", self.wireless), ("cable", self.cable)] {
            if let Some(id) = id {
                r += &format!("{key} = \"{id}\"\n");
            }
        }
        // The two, the wheel and the two at the side.
        r + &format!("buttons = \"{}\"\ntested = false\n", if self.buttons <= 5 { "usual" } else { "more" })
    }
}

/// The `hidraw` of what may be a mouse that drg does not know yet, and could.
pub fn unknown(paths: &Paths) -> Vec<String> {
    unknown_at(Path::new("/"), &models(paths).0).into_iter().map(|(node, ..)| node).collect()
}

fn unknown_at(root: &Path, models: &[Model]) -> Vec<(String, Id, &'static Protocol)> {
    children(&root.join("sys/class/hidraw")).iter().filter_map(|d| {
        let (id, descriptor) = hidraw(d)?;
        let p = PROTOCOLS.into_iter().find(|p| (p.speaks)(&descriptor) && !(p.is_receiver)(id))?;
        (!models.iter().any(|m| m.ids().any(|i| i == id))).then(|| Some((d.file_name()?.to_str()?.to_owned(), id, p)))?
    }).collect()
}

/// Asks one of `unknown` what it is. It needs root, because nobody else can open it.
pub fn report(node: &str) -> Res<Report> {
    let all = unknown_at(Path::new("/"), &[]);
    let (_, id, p) = all.iter().find(|(n, ..)| n == node).ok_or("That is not a mouse that drg could talk to.")?;
    open(&Path::new("/dev").join(node), |w| (p.report)(w, *id)).map_err(|e| match e {
        Problem::Refused => "It says that it is not a mouse, or something that makes no sense.".into(),
        e => e.into(),
    })
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use super::{Charge, Choice, Model, RATES, Report, Seen, Steps, battery_at, find_at, unknown_at, wanted, without_game};
    use crate::{devices::Id, paths::Paths, settings::Prefs};

    /// Those of the repo.
    fn models() -> Vec<Model> {
        let mut paths = Paths::from_env().unwrap();
        paths.repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        paths.data = "/nowhere".into();
        let (all, wrong) = super::models(&paths);
        assert!(wrong.is_empty(), "{}", wrong.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"));
        all
    }

    /// Every file is right, no mouse is twice, and the ones that came with what they answered
    /// still make sense of it.
    #[test]
    fn the_files_of_the_mice() {
        let all = models();
        assert!(all.len() >= 3);
        let mut ids: Vec<String> = all.iter().flat_map(Model::ids).map(|i| i.to_string()).collect();
        let many = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), many, "two files for the same mouse");
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../devices/mice");
        for f in fs::read_dir(dir).unwrap().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "answers")) {
            let id = f.file_stem().unwrap().to_str().unwrap();
            let m = all.iter().find(|m| m.id == id).unwrap_or_else(|| panic!("{id}.answers without its {id}.toml"));
            let p = m.protocol().unwrap();
            let mut wire = (p.replay)(&fs::read_to_string(&f).unwrap()).unwrap_or_else(|| panic!("{id}.answers cannot be read"));
            let seen = (p.look)(&mut *wire, m.wireless.is_some(), m.dpi.as_ref()).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert!(!seen.rates.is_empty() && seen.dpis.nearest(seen.now.dpi) == Some(seen.now.dpi), "{id}: {seen:?}");
        }
    }

    #[test]
    fn files_that_are_wrong() {
        let good = "name = \"X\"\nprotocol = \"hidpp20\"\ncable = \"046d:c09b\"\nbuttons = \"usual\"\n";
        assert!(Model::parse("x", good).is_ok());
        for (from, to) in [("hidpp20", "other"), ("cable", "cables"), ("usual", "more"), ("c09b", "c54d"), ("046d:c09b", "*"), ("cable = \"046d:c09b\"\n", "")] {
            assert!(Model::parse("x", &good.replace(from, to)).is_err(), "{to}");
        }
        let dpi = |d: &str| Model::parse("x", &format!("{good}dpi = \"{d}\"")).map(|m| m.dpi.unwrap().nearest(830));
        assert_eq!(dpi("100-12000/50").unwrap(), Some(850));
        assert_eq!(dpi("100-500/50, 600-12000/200").unwrap(), Some(800));
        assert!(dpi("100-50/10").is_err() && dpi("100").is_err() && dpi("100-200/0").is_err());
    }

    #[test]
    fn a_report_makes_its_file() {
        let id = Id::parse;
        let mut r = Report { protocol: "hidpp20".into(), name: "G305 \"Lightspeed\"".into(), wireless: id("046d:4074"), cable: None, buttons: 5, seen: true, answers: String::new() };
        let m = Model::parse(&r.id(), &r.toml()).unwrap();
        assert_eq!((m.id.as_str(), m.name.as_str(), m.tested), ("g305-lightspeed", "G305 \"Lightspeed\"", false));
        r.buttons = 11;
        assert!(Model::parse("x", &r.toml()).is_err());
    }

    #[test]
    fn a_game_has_its_own() {
        let mut p = Prefs::default();
        let (desk, game) = (Choice { dpi: 1600, rate: 1000 }, Choice { dpi: 800, rate: 4000 });
        assert_eq!(wanted(&p, "x", true), None);
        p.game_mice.insert("x".into(), game);
        assert_eq!((wanted(&p, "x", false), wanted(&p, "x", true)), (None, Some(game)));
        p.mice.insert("x".into(), desk);
        assert_eq!((wanted(&p, "x", false), wanted(&p, "x", true), wanted(&p, "y", true)), (Some(desk), Some(game), None));
        // What is seen during the game is not what there is without it.
        let seen = Seen { now: game, by_itself: false, dpis: Steps::default(), rates: RATES.to_vec() };
        assert_eq!((without_game(&p, "x", &seen, true), without_game(&p, "x", &seen, false)), ((desk, false), (game, false)));
        p.mice.clear();
        assert_eq!(without_game(&p, "x", &seen, true), (game, true));
    }

    #[test]
    fn odd_lists() {
        assert_eq!(Steps::parse(&[]).nearest(800), None);
        assert_eq!(Steps::parse(&[0xe0, 50, 3, 32, 0]).nearest(800), None, "a step from nowhere");
        assert_eq!(Steps::parse(&[1, 144, 3, 32, 6, 64, 0, 0, 9, 9]).nearest(1000), Some(800));
        assert_eq!(Steps::parse(&[0, 100, 0xe0, 0, 0, 200]).nearest(150), Some(150));
    }

    #[test]
    fn finds_the_part_that_answers() {
        let d = tempfile::tempdir().unwrap();
        let put = |n: u8, id: &str, descriptor: &[u8]| {
            let dir = d.path().join(format!("sys/class/hidraw/hidraw{n}/device"));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("uevent"), format!("DRIVER=x\nHID_ID={id}\nHID_NAME=y\n")).unwrap();
            fs::write(dir.join("report_descriptor"), descriptor).unwrap();
        };
        put(0, "0003:0000046D:0000C54D", &[0x85, 0x11]); // the receiver
        put(1, "0003:0000046D:000040A9", &[1, 0x85, 0x10, 0x85, 0x11]);
        put(2, "0003:0000046D:0000C09B", &[0x85, 0x02]); // the cable, but not the one that answers
        put(3, "0003:0000046D:0000C09B", &[0x85, 0x11]);
        put(4, "0003:000005AC:000040A9", &[0x85, 0x11]);
        let models = models();
        let all: Vec<_> = find_at(d.path(), &models).into_iter().map(|m| (m.model.id.as_str(), m.wireless, m.node.file_name().unwrap().to_str().unwrap().to_owned())).collect();
        assert_eq!(all, [("superlight-2", false, "hidraw3".into()), ("superlight-2", true, "hidraw1".into())]);
        put(5, "0003:0000046D:00004074", &[0x85, 0x11]); // one without a file
        let others: Vec<_> = unknown_at(d.path(), &models).into_iter().map(|(n, id, _)| (n, id.to_string())).collect();
        assert_eq!(others, [("hidraw4".to_owned(), "05ac:40a9".to_owned()), ("hidraw5".to_owned(), "046d:4074".to_owned())], "never the receiver");
    }

    #[test]
    fn the_battery_of_a_mouse_and_of_nothing_else() {
        let d = tempfile::tempdir().unwrap();
        let put = |name: &str, online: &str, axes: &str| {
            let dir = d.path().join("sys/class/power_supply").join(name);
            fs::create_dir_all(dir.join("device/input/input7/capabilities")).unwrap();
            for (f, t) in [("scope", "Device"), ("online", online), ("capacity", "83"), ("status", "Discharging"), ("device/input/input7/capabilities/rel", axes)] {
                fs::write(dir.join(f), format!("{t}\n")).unwrap();
            }
        };
        fs::create_dir_all(d.path().join("sys/class/power_supply/BAT0")).unwrap();
        put("hidpp_battery_0", "1", "0");
        put("hidpp_battery_1", "0", "1943");
        assert_eq!(battery_at(d.path()), None, "a keyboard, and a mouse that is off");
        put("hidpp_battery_1", "1", "1943");
        assert_eq!(battery_at(d.path()), Some(Charge { percent: 83, charging: false }));
    }
}

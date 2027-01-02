//! Headsets with a receiver: the battery, the ChatMix dial and what they have inside. Those with
//! a file in devices/headsets, in their own language; the others, with HeadsetControl if it is
//! installed.
//!
//! It comes from ssct, and shares its settings: whoever had it finds everything as it was.

mod nova;

use std::{
    fs,
    fs::File,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    Failure, Res,
    devices::{self, Id},
    hid::{self, Answer, Problem, Wire, numbers},
    paths::{Paths, write_file},
    system::{children, text},
};

/// A language that headsets speak. To add one: a file in this folder with these functions, and
/// its name in `PROTOCOLS`.
pub struct Protocol {
    /// In the files of the headsets.
    pub name: &'static str,
    /// Of the parts that a USB device has, the one that answers.
    interface: u8,
    look: fn(&mut dyn Wire, &Model) -> Answer<State>,
    /// Hearing one's own voice, from 0 to 128.
    sidetone: fn(&mut dyn Wire, &Model, u8) -> Answer<()>,
    /// Minutes with nothing to do, and 0 for never.
    off_after: fn(&mut dyn Wire, &Model, u8) -> Answer<()>,
    /// One of `PRESETS`.
    preset: fn(&mut dyn Wire, &Model, u8) -> Answer<()>,
}

const PROTOCOLS: [&Protocol; 1] = [&nova::NOVA];
const PRESETS: [&str; 4] = ["Flat", "Bass", "Focus", "Smiley"];

/// How a headset says what is left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Battery {
    /// From 0 to 4.
    Levels,
    Percent,
}

/// A file of devices/headsets.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    #[serde(skip)]
    pub id: String,
    pub name: String,
    pub protocol: String,
    /// The numbers of its receiver.
    pub ids: Vec<Id>,
    battery: Battery,
    /// It has the dial between the game and the chat.
    #[serde(default)]
    chatmix: bool,
    /// One can hear one's own voice.
    #[serde(default)]
    sidetone: bool,
    /// What it is told has to be saved apart, or it is forgotten.
    #[serde(default)]
    save: bool,
    #[serde(default)]
    pub tested: bool,
}

impl Model {
    fn protocol(&self) -> Option<&'static Protocol> {
        PROTOCOLS.into_iter().find(|p| p.name == self.protocol)
    }

    pub fn parse(id: &str, text: &str) -> Res<Self> {
        let m: Self = toml::from_str(text).map_err(|e| Failure(format!("{id}: {e}")))?;
        if m.protocol().is_none() {
            return Err(Failure(format!("{id}: protocol: the ones there are: {}.", PROTOCOLS.map(|p| p.name).join(", "))));
        }
        if m.ids.is_empty() {
            return Err(Failure(format!("{id}: ids: it needs at least one.")));
        }
        Ok(Self { id: id.to_owned(), ..m })
    }
}

/// Those that have a file, and what is wrong with the files that are.
pub fn models(paths: &Paths) -> (Vec<Model>, Vec<Failure>) {
    devices::all(paths, "headsets", Model::parse)
}

/// How a headset is, and what it can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub name: String,
    /// The receiver may be plugged in with the headset off.
    pub on: bool,
    pub battery: Option<u8>,
    pub charging: bool,
    /// The ChatMix dial: from 0, only the chat, to 128, only the rest. In the middle, 64, both.
    pub dial: Option<u8>,
    pub sidetone: bool,
    /// The names of the equalizers that it has inside.
    pub presets: Vec<&'static str>,
    pub off_after: bool,
}

/// One that is plugged in, open to talk to it.
pub enum Link {
    Own(Box<Model>, File),
    Program,
}

fn find(root: &Path, models: &[Model]) -> Option<(Model, PathBuf)> {
    children(&root.join("sys/class/hidraw")).iter().find_map(|d| {
        let (id, _) = numbers(d)?;
        let m = models.iter().find(|m| m.ids.contains(&id))?;
        let part = u8::from_str_radix(&text(&d.join("device/../bInterfaceNumber"))?, 16).ok()?;
        (part == m.protocol()?.interface).then(|| (m.clone(), root.join("dev").join(d.file_name().unwrap_or_default())))
    })
}

/// What is plugged in, to know if something changed.
pub fn plugged() -> Vec<String> {
    children(Path::new("/sys/class/hidraw")).iter().filter_map(|d| Some(format!("{} {}", d.file_name()?.to_string_lossy(), numbers(d)?.0))).collect()
}

/// `None`: there is none. HeadsetControl, only for those without a file.
pub fn open(models: &[Model]) -> Option<Answer<Link>> {
    if let Some((m, node)) = find(Path::new("/"), models) {
        return Some(hid::file(&node).map(|f| Link::Own(Box::new(m), f)));
    }
    Link::Program.look().is_ok().then_some(Ok(Link::Program))
}

impl Link {
    pub fn look(&mut self) -> Answer<State> {
        match self {
            Self::Own(m, f) => (m.protocol().ok_or(Problem::Refused)?.look)(f, m),
            Self::Program => parse(&program(&["-b", "-m", "-o", "json"]).ok_or(Problem::Away)?).ok_or(Problem::Away),
        }
    }

    pub fn is_program(&self) -> bool {
        matches!(self, Self::Program)
    }

    pub fn sidetone(&mut self, level: u8) -> Answer<()> {
        match self {
            Self::Own(m, f) => (m.protocol().ok_or(Problem::Refused)?.sidetone)(f, m, level),
            Self::Program => tell(&["-s", &level.min(128).to_string()]),
        }
    }

    pub fn off_after(&mut self, minutes: u8) -> Answer<()> {
        match self {
            Self::Own(m, f) => (m.protocol().ok_or(Problem::Refused)?.off_after)(f, m, minutes),
            Self::Program => tell(&["-i", &minutes.to_string()]),
        }
    }

    pub fn preset(&mut self, which: u8) -> Answer<()> {
        match self {
            Self::Own(m, f) => (m.protocol().ok_or(Problem::Refused)?.preset)(f, m, which),
            Self::Program => tell(&["-p", &which.to_string()]),
        }
    }
}

fn program(args: &[&str]) -> Option<Vec<u8>> {
    let r = Command::new("headsetcontrol").args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    Some(r.stdout)
}

fn tell(args: &[&str]) -> Answer<()> {
    program(args).map(drop).ok_or(Problem::Refused)
}

/// What `headsetcontrol -o json` says of the first one.
fn parse(json: &[u8]) -> Option<State> {
    let all: Value = serde_json::from_slice(json).ok()?;
    let d = all["devices"].as_array()?.first()?;
    let status = d["battery"]["status"].as_str().unwrap_or_default();
    let on = matches!(status, "BATTERY_AVAILABLE" | "BATTERY_CHARGING");
    let number = |v: &Value, most: u64| v.as_u64().filter(|_| on).map(|n| n.min(most) as u8);
    let can = |what: &str| d["capabilities"].as_array().is_some_and(|c| c.iter().any(|c| c == what));
    let many = d["equalizer_presets"].as_object().map_or(0, serde_json::Map::len);
    Some(State {
        name: d["device"].as_str().unwrap_or("Headset").to_owned(),
        on,
        battery: number(&d["battery"]["level"], 100),
        charging: status == "BATTERY_CHARGING",
        dial: number(&d["chatmix"], 128),
        sidetone: can("CAP_SIDETONE"),
        // Only if they are the usual ones: others would go by another name.
        presets: if many == PRESETS.len() { PRESETS.to_vec() } else { Vec::new() },
        off_after: can("CAP_INACTIVE_TIME"),
    })
}

/// What is chosen, in the file of ssct.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// The sound goes to the headset when it turns on.
    pub autoswitch: bool,
    /// And back to where it was when it turns off.
    pub restore_output: bool,
    /// The dial sets the volume of the programs.
    pub chatmix: bool,
    pub chatmix_invert: bool,
    /// Part of the name of the programs that count as chat.
    pub chat_apps: Vec<String>,
    /// Part of the name that PipeWire gives to the headset.
    pub sink_match: String,
    /// `None` in these three: as the headset has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sidetone: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inactive_minutes: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eq_preset: Option<u8>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            autoswitch: true,
            restore_output: true,
            chatmix: true,
            chatmix_invert: false,
            chat_apps: ["discord", "vesktop", "webcord", "teamspeak", "mumble", "zoom", "teams", "telegram", "signal", "skype", "slack", "element"].map(str::to_owned).to_vec(),
            sink_match: "SteelSeries".to_owned(),
            sidetone: None,
            inactive_minutes: None,
            eq_preset: None,
        }
    }
}

impl Config {
    fn file(paths: &Paths) -> PathBuf {
        paths.config.join("ssct/config.toml")
    }

    /// One that cannot be read counts as none, but it is not written over.
    pub fn load(paths: &Paths) -> Res<Self> {
        let file = Self::file(paths);
        match fs::read_to_string(&file) {
            Ok(text) => toml::from_str(&text).map_err(|e| Failure(format!("{}: {e}", file.display()))),
            Err(_) => Ok(Self::default()),
        }
    }

    pub fn change(paths: &Paths, how: impl FnOnce(&mut Self)) -> Res<Self> {
        let mut c = Self::load(paths)?;
        how(&mut c);
        write_file(&Self::file(paths), &toml::to_string(&c).map_err(|e| Failure(e.to_string()))?)?;
        Ok(c)
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use super::{Config, Model, find, models, parse};
    use crate::paths::Paths;

    fn paths(data: &Path) -> Paths {
        let mut p = Paths::from_env().unwrap();
        p.repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        (p.data, p.config) = (data.join("data"), data.join("config"));
        p
    }

    #[test]
    fn the_files_of_the_headsets() {
        let (all, wrong) = models(&paths(Path::new("/nonexistent")));
        assert!(wrong.is_empty(), "{}", wrong.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"));
        let mut ids: Vec<String> = all.iter().flat_map(|m| &m.ids).map(ToString::to_string).collect();
        let many = ids.len();
        ids.sort();
        ids.dedup();
        assert!(ids.len() == many && many > 8, "two files for the same headset");
        assert!(Model::parse("x", "name = \"X\"\nprotocol = \"nova\"\nids = []\nbattery = \"levels\"\n").is_err());
    }

    #[test]
    fn finds_the_part_that_answers() {
        let d = tempfile::tempdir().unwrap();
        for (n, id, part) in [(0, "00002202", "05"), (1, "00002202", "03"), (2, "00001234", "03")] {
            let dir = d.path().join(format!("sys/class/hidraw/hidraw{n}"));
            fs::create_dir_all(dir.join("device")).unwrap();
            fs::write(dir.join("bInterfaceNumber"), format!("{part}\n")).unwrap();
            fs::write(dir.join("device/uevent"), format!("HID_ID=0003:00001038:{id}\n")).unwrap();
            fs::write(dir.join("device/report_descriptor"), [6]).unwrap();
        }
        let (m, node) = find(d.path(), &models(&paths(d.path())).0).unwrap();
        assert_eq!((m.id.as_str(), node.file_name().unwrap().to_str()), ("arctis-nova-7", Some("hidraw1")));
    }

    #[test]
    fn what_headsetcontrol_says() {
        let s = parse(br#"{"device_count":1,"devices":[{"device":"HyperX Cloud","capabilities":["CAP_SIDETONE","CAP_BATTERY_STATUS"],"battery":{"status":"BATTERY_CHARGING","level":40}}]}"#).unwrap();
        assert_eq!((s.name.as_str(), s.on, s.charging, s.battery, s.dial, s.sidetone, s.off_after), ("HyperX Cloud", true, true, Some(40), None, true, false));
        let s = parse(br#"{"devices":[{"device":"X","chatmix":64,"battery":{"status":"BATTERY_UNAVAILABLE","level":-1}}]}"#).unwrap();
        assert_eq!((s.on, s.battery, s.dial), (false, None, None));
        assert!(parse(br#"{"device_count":0,"devices":[]}"#).is_none() && parse(b"").is_none());
    }

    #[test]
    fn the_settings_of_ssct_stay() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        assert_eq!(Config::load(&p).unwrap(), Config::default());
        fs::create_dir_all(p.config.join("ssct")).unwrap();
        fs::write(p.config.join("ssct/config.toml"), "autoswitch = true\nrestore_output = true\nchatmix = true\nchatmix_invert = true\nchat_apps = [\"discord\"]\nsink_match = \"SteelSeries\"\nsidetone = 48\n").unwrap();
        let c = Config::change(&p, |c| c.inactive_minutes = Some(30)).unwrap();
        assert_eq!((c.chatmix_invert, c.chat_apps.len(), c.sidetone, c.inactive_minutes), (true, 1, Some(48), Some(30)));
        assert_eq!(Config::load(&p).unwrap(), c);
        fs::write(p.config.join("ssct/config.toml"), "chatmix = 7").unwrap();
        assert!(Config::change(&p, |_| ()).is_err(), "what cannot be read is not written over");
    }
}

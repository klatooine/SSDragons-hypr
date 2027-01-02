//! What ssct does, inside drg: the sound goes to the headset when it turns on and back when it
//! turns off, and the ChatMix dial sets the volume of the programs.

use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Condvar, Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use drg_core::{
    apply::run_quiet,
    equalizer,
    headset::{self, Config, Link, State},
    hid::Problem,
    paths::{Paths, write_file},
};
use iced::futures::Stream;
use serde_json::Value;

use crate::feeds::worker;

/// The dial is followed this often, and the rest of the time there is less to look at.
const DIAL: Duration = Duration::from_millis(400);
const CALM: Duration = Duration::from_secs(1);
/// With nothing plugged in.
const NOTHING: Duration = Duration::from_secs(3);
/// After starting, what the headset left when the computer went off may still need fixing, and
/// the outputs take a while to show up.
const START: Duration = Duration::from_secs(30);
/// Between one thing and the next one that it is told.
const BREATH: Duration = Duration::from_millis(20);
/// How many questions in a row may stay without an answer.
const SILENT: u8 = 3;
/// This close to the middle is the middle.
const MIDDLE: i32 = 3;

/// What is known of the one that is plugged in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Now {
    Here(State),
    /// There is one, but it cannot be talked to.
    NotAllowed,
}

static CHANGED: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

/// The settings are others: they are read now.
pub fn changed() {
    *CHANGED.0.lock().unwrap_or_else(PoisonError::into_inner) = true;
    CHANGED.1.notify_all();
}

/// Whether they changed meanwhile.
fn rest(how_long: Duration) -> bool {
    let guard = CHANGED.0.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut guard, _) = CHANGED.1.wait_timeout_while(guard, how_long, |c| !*c).unwrap_or_else(PoisonError::into_inner);
    std::mem::take(&mut guard)
}

/// ssct is running by itself: two doing the same would get in each other's way.
pub fn is_ssct_running() -> bool {
    fs::read_dir("/proc").into_iter().flatten().flatten().any(|p| fs::read_to_string(p.path().join("comm")).is_ok_and(|c| c.trim() == "ssct"))
}

// ── The outputs ──

fn pactl(args: &[&str]) -> Option<String> {
    let r = Command::new("pactl").args(args).env("LC_ALL", "C.UTF-8").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    r.status.success().then(|| String::from_utf8_lossy(&r.stdout).trim().to_owned())
}

fn outputs() -> Vec<String> {
    let all = pactl(&["list", "short", "sinks"]).unwrap_or_default();
    all.lines().filter_map(|l| l.split('\t').nth(1)).filter(|n| *n != equalizer::NODE).map(str::to_owned).collect()
}

fn output_in_use() -> Option<String> {
    pactl(&["get-default-sink"]).filter(|s| !s.is_empty())
}

fn send_to(output: &str) {
    run_quiet("pactl", &["set-default-sink", output]);
}

fn is_headset(output: &str, c: &Config) -> bool {
    !c.sink_match.is_empty() && output.to_lowercase().contains(&c.sink_match.to_lowercase())
}

/// Where the sound goes back to: where it was, if it is still there. With `any`, if not, the
/// first one that is not the headset, and rather the speakers than a monitor.
fn way_back(before: Option<&str>, outputs: &[String], c: &Config, any: bool) -> Option<String> {
    let others: Vec<&String> = outputs.iter().filter(|o| !is_headset(o, c)).collect();
    if let Some(b) = others.iter().find(|o| Some(o.as_str()) == before) {
        return Some((*b).clone());
    }
    let digital = |o: &str| ["hdmi", "iec958", "displayport"].iter().any(|d| o.to_lowercase().contains(d));
    others.iter().find(|o| !digital(o)).or(others.first()).filter(|_| any).map(|o| (*o).clone())
}

// ── ChatMix ──

/// How loud the game and the chat are for a position of the dial, from 0 to 100.
fn volumes(dial: u8, upside_down: bool) -> (u8, u8) {
    let far = i32::from(dial) - 64;
    let far = if far.abs() <= MIDDLE { 0 } else if upside_down { -far } else { far };
    let less = (100 - far.abs() * 100 / 64).max(0) as u8;
    if far > 0 { (100, less) } else { (less, 100) }
}

/// What is playing: its number, its volume and who it is.
fn playing(json: &str) -> Vec<(u64, String)> {
    let all: Vec<Value> = serde_json::from_str(json).unwrap_or_default();
    all.iter()
        .filter_map(|s| {
            let word = |w: &str| s["properties"][w].as_str().unwrap_or_default();
            // What comes out of the equalizer has everything inside, the chat too.
            if word("node.name").starts_with(equalizer::NODE) {
                return None;
            }
            Some((s["index"].as_u64()?, format!("{} {}", word("application.name"), word("application.process.binary")).to_lowercase()))
        })
        .collect()
}

fn is_chat(who: &str, c: &Config) -> bool {
    c.chat_apps.iter().any(|a| !a.trim().is_empty() && who.contains(&a.trim().to_lowercase()))
}

// ── All together ──

/// What the headset was told last, so that it is told only once.
#[derive(Default)]
struct Told {
    sidetone: Option<u8>,
    off_after: Option<u32>,
    preset: Option<u8>,
}

struct Engine {
    paths: Paths,
    config: Config,
    /// The output before the headset. Also in a file: the computer may go off with it on.
    before: Option<String>,
    told: Told,
    /// What each program was left at.
    set: HashMap<u64, u8>,
    until: Instant,
    was_on: bool,
    /// ssct does it.
    only_looks: bool,
}

impl Engine {
    fn kept(&self) -> PathBuf {
        self.paths.state.with_file_name("ssct").join("previous-sink")
    }

    fn remember(&mut self, output: Option<String>) {
        if self.before == output {
            return;
        }
        let r = match &output {
            Some(o) => write_file(&self.kept(), o).map_err(|e| e.to_string()),
            None => fs::remove_file(self.kept()).map_err(|e| e.to_string()),
        };
        if let Err(e) = r {
            eprintln!("The headset: {e}");
        }
        self.before = output;
    }

    fn switch_to_headset(&mut self) {
        let Some(mine) = outputs().into_iter().find(|o| is_headset(o, &self.config)) else { return };
        let now = output_in_use();
        if now.as_ref() != Some(&mine) {
            if now.is_some() {
                self.remember(now);
            }
            send_to(&mine);
        }
    }

    /// Whether there is nothing left to do. With `any`, as `way_back`.
    fn back(&mut self, any: bool) -> bool {
        let outputs = outputs();
        if !outputs.iter().any(|o| is_headset(o, &self.config)) {
            return !any;
        }
        // Somebody chose another one meanwhile.
        if !output_in_use().is_some_and(|o| is_headset(&o, &self.config)) {
            if !any {
                self.remember(None);
            }
            return true;
        }
        let Some(to) = way_back(self.before.as_deref(), &outputs, &self.config, any) else { return false };
        send_to(&to);
        self.remember(None);
        true
    }

    fn tell(&mut self, link: &mut Link) {
        let c = &self.config;
        let mut all: Vec<Result<(), Problem>> = Vec::new();
        if c.sidetone.is_some() && c.sidetone != self.told.sidetone {
            self.told.sidetone = c.sidetone;
            all.extend(c.sidetone.map(|s| link.sidetone(s)));
            thread::sleep(BREATH);
        }
        if c.inactive_minutes.is_some() && c.inactive_minutes != self.told.off_after {
            self.told.off_after = c.inactive_minutes;
            all.extend(c.inactive_minutes.map(|m| link.off_after(m.min(90) as u8)));
            thread::sleep(BREATH);
        }
        if c.eq_preset.is_some() && c.eq_preset != self.told.preset {
            self.told.preset = c.eq_preset;
            all.extend(c.eq_preset.map(|p| link.preset(p)));
        }
        for e in all.into_iter().filter_map(Result::err) {
            eprintln!("The headset: {e}");
        }
    }

    fn mix(&mut self, dial: u8) {
        let (game, chat) = volumes(dial, self.config.chatmix_invert);
        // In the middle, with nobody to put back, there is nothing to look at.
        if (game, chat) == (100, 100) && self.set.values().all(|v| *v == 100) {
            return;
        }
        let all = playing(&pactl(&["-f", "json", "list", "sink-inputs"]).unwrap_or_default());
        for (n, who) in &all {
            let v = if is_chat(who, &self.config) { chat } else { game };
            if self.set.insert(*n, v) != Some(v) {
                set_volume(*n, v);
            }
        }
        self.set.retain(|n, _| all.iter().any(|(m, _)| m == n));
    }

    /// Every program as it was.
    fn unmix(&mut self) {
        if self.set.values().all(|v| *v == 100) {
            return self.set.clear();
        }
        let all = playing(&pactl(&["-f", "json", "list", "sink-inputs"]).unwrap_or_default());
        for (n, v) in self.set.drain() {
            if v != 100 && all.iter().any(|(m, _)| *m == n) {
                set_volume(n, 100);
            }
        }
    }

    /// Whatever there is to do with what it says.
    fn act(&mut self, s: &State, link: &mut Link) {
        if s.on != self.was_on {
            self.only_looks = is_ssct_running();
        }
        let first = Instant::now() < self.until;
        if self.only_looks {
            self.was_on = s.on;
            return;
        }
        if s.on && !self.was_on {
            self.told = Told::default();
            if self.config.autoswitch {
                self.switch_to_headset();
            }
        } else if !s.on && self.was_on {
            self.unmix();
            if self.config.restore_output {
                self.back(false);
            }
        }
        self.was_on = s.on;
        if first && (s.on || !self.config.restore_output || self.back(true)) {
            self.until = Instant::now();
        }
        if !s.on {
            return;
        }
        self.tell(link);
        match s.dial.filter(|_| self.config.chatmix) {
            Some(d) => self.mix(d),
            None => self.unmix(),
        }
    }

    /// It was unplugged.
    fn gone(&mut self) {
        if std::mem::take(&mut self.was_on) && !self.only_looks {
            self.unmix();
            if self.config.restore_output {
                self.back(false);
            }
        }
    }

    fn read(&mut self) {
        match Config::load(&self.paths) {
            // One that has just been turned around has to sound that way now.
            Ok(c) => self.config = c,
            Err(e) => eprintln!("{e}"),
        }
        self.only_looks = is_ssct_running();
    }
}

fn set_volume(n: u64, percent: u8) {
    run_quiet("pactl", &["set-sink-input-volume", &n.to_string(), &format!("{percent}%")]);
}

pub fn watch() -> impl Stream<Item = Option<Now>> {
    worker("headset", |emit| {
        let Ok(paths) = Paths::from_env() else { return };
        let mut e = Engine { config: Config::default(), before: None, told: Told::default(), set: HashMap::new(), until: Instant::now() + START, was_on: false, only_looks: false, paths };
        e.before = fs::read_to_string(e.kept()).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
        e.read();
        let (mut link, mut looked, mut last, mut silent) = (None::<Link>, None, None, 0);
        loop {
            let mut now = None;
            if link.is_none() {
                // HeadsetControl is a program to start: only if something was plugged in.
                let there = headset::plugged();
                if looked.as_ref() != Some(&there) {
                    match headset::open(&headset::models(&e.paths).0) {
                        Some(Ok(l)) => link = Some(l),
                        // udev has not given the permission yet, or there is no rule.
                        Some(Err(_)) => now = Some(Now::NotAllowed),
                        None => looked = Some(there),
                    }
                }
            }
            let mut wait = NOTHING;
            if let Some(l) = &mut link {
                match l.look() {
                    Ok(s) => {
                        silent = 0;
                        e.act(&s, l);
                        wait = if s.on && s.dial.is_some() && e.config.chatmix && !l.is_program() { DIAL } else { CALM };
                        now = Some(Now::Here(s));
                    }
                    // Not to answer once does not mean that it went away.
                    Err(_) if silent < SILENT => {
                        silent += 1;
                        wait = DIAL;
                        now = last.clone().flatten();
                    }
                    Err(_) => {
                        silent = 0;
                        e.gone();
                        (link, looked) = (None, None);
                        wait = CALM;
                    }
                }
            }
            if last.as_ref() != Some(&now) {
                last = Some(now.clone());
                if !emit(now) {
                    return;
                }
            }
            if rest(wait) {
                e.read();
                looked = None;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{Config, is_chat, playing, volumes, way_back};

    #[test]
    fn the_dial() {
        assert_eq!((volumes(64, false), volumes(66, false)), ((100, 100), (100, 100)));
        assert_eq!((volumes(128, false), volumes(0, false), volumes(96, false)), ((100, 0), (0, 100), (100, 50)));
        assert_eq!((volumes(128, true), volumes(32, true)), ((0, 100), (100, 50)));
    }

    #[test]
    fn where_the_sound_goes_back() {
        let all = ["alsa_output.usb-SteelSeries_Arctis_Nova_7-00.analog-stereo", "alsa_output.pci-0000_02_00.1.hdmi-stereo", "alsa_output.usb-ACTIONS_Pebble_V3-00.analog-stereo"].map(str::to_owned);
        let c = Config::default();
        let to = |before: Option<&str>, all: &[String], any| way_back(before, all, &c, any);
        assert_eq!(to(Some(&all[1]), &all, false).as_ref(), Some(&all[1]));
        assert_eq!(to(None, &all, true).as_ref(), Some(&all[2]), "rather the speakers than a monitor");
        assert_eq!(to(Some("gone"), &all, true).as_ref(), Some(&all[2]));
        assert_eq!((to(None, &all, false), to(Some(&all[0]), &all, false), to(None, &all[..1], true)), (None, None, None));
    }

    #[test]
    fn who_is_playing() {
        let json = r#"[
          {"index":7,"properties":{"application.name":"WEBRTC VoiceEngine","application.process.binary":"Discord"}},
          {"index":8,"properties":{"application.name":"Firefox","application.process.binary":"firefox"}},
          {"index":9,"properties":{"node.name":"drg.equalizer.output"}}]"#;
        let all = playing(json);
        let c = Config::default();
        assert_eq!(all.iter().map(|(n, who)| (*n, is_chat(who, &c))).collect::<Vec<_>>(), [(7, true), (8, false)]);
        assert!(!is_chat("firefox", &Config { chat_apps: vec![String::new(), " ".into()], ..c }));
        assert!(playing("").is_empty());
    }
}

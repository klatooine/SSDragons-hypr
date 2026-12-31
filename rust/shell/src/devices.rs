//! Where the sound comes out and goes in: speakers, headphones, screens, microphones.

use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use drg_core::{apply::run_quiet, equalizer};
use iced::futures::Stream;
use serde::Deserialize;

use crate::feeds::worker;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// For recording, not for listening.
    pub input: bool,
    pub label: String,
    pub in_use: bool,
    name: String,
    port: Option<String>,
}

#[derive(Deserialize)]
struct Raw {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    ports: Vec<Port>,
    active_port: Option<String>,
}

#[derive(Deserialize)]
struct Port {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    availability: String,
}

fn ask(args: &[&str]) -> String {
    let r = Command::new("pactl").args(args).env("LC_ALL", "C.UTF-8").stdin(Stdio::null()).stderr(Stdio::null()).output();
    r.map(|r| String::from_utf8_lossy(&r.stdout).trim().to_owned()).unwrap_or_default()
}

fn parse(json: &str, default: &str, input: bool) -> Vec<Device> {
    let raw: Vec<Raw> = serde_json::from_str(json).unwrap_or_default();
    let mut all = Vec::new();
    // The "monitor" of an output records what is playing: it is not a microphone.
    // The equalizer sends what it gets to the output in use: it is not one more.
    for d in raw.into_iter().filter(|d| !d.name.ends_with(".monitor") && d.name != equalizer::NODE) {
        let is_default = d.name == default;
        let there: Vec<&Port> = d.ports.iter().filter(|p| p.availability != "not available").collect();
        if there.len() < 2 {
            let label = match there.first() {
                // "Built-in Audio Analog Stereo" says less than "Speakers".
                Some(p) if !p.description.is_empty() && !d.description.contains(&p.description) => format!("{} · {}", p.description, d.description),
                _ => d.description.clone(),
            };
            all.push(Device { input, label, in_use: is_default, name: d.name, port: None });
            continue;
        }
        for p in there {
            let in_use = is_default && d.active_port.as_ref() == Some(&p.name);
            all.push(Device { input, label: format!("{} · {}", p.description, d.description), in_use, name: d.name.clone(), port: Some(p.name.clone()) });
        }
    }
    all
}

fn all() -> Vec<Device> {
    let mut v = parse(&ask(&["-f", "json", "list", "sinks"]), &ask(&["get-default-sink"]), false);
    v.extend(parse(&ask(&["-f", "json", "list", "sources"]), &ask(&["get-default-source"]), true));
    v
}

/// Follows what is plugged and unplugged, while the panel is open.
pub fn watch() -> impl Stream<Item = Vec<Device>> {
    worker("devices", |emit| {
        let Ok(mut child) = Command::new("pactl").arg("subscribe").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return };
        let mut lines = BufReader::new(child.stdout.take().expect("it was asked for")).lines().map_while(Result::ok);
        let mut before = None;
        loop {
            let now = all();
            // It is sent even if nothing changed, to notice that the panel was closed.
            if !emit(now.clone()) {
                break;
            }
            // Dragging the volume sends dozens of these: the names only matter now and then.
            if before.replace(now).is_some() {
                thread::sleep(Duration::from_millis(250));
            }
            if !lines.any(|l| ["sink", "source", "card", "server"].iter().any(|w| l.contains(&format!("on {w} "))) || l.contains("on server")) {
                break;
            }
        }
        let _ = child.kill();
        let _ = child.wait();
    })
}

/// Sends the sound there, or records from there.
pub fn choose(d: &Device) {
    let d = d.clone();
    thread::spawn(move || {
        let kind = if d.input { "source" } else { "sink" };
        run_quiet("pactl", &[&format!("set-default-{kind}"), &d.name]);
        if let Some(p) = &d.port {
            run_quiet("pactl", &[&format!("set-{kind}-port"), &d.name, p]);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn devices() {
        let json = r#"[
          {"name":"alsa.analog","description":"Built-in Audio","active_port":"hp","ports":[
            {"name":"spk","description":"Speakers","availability":"availability unknown"},
            {"name":"hp","description":"Headphones","availability":"available"},
            {"name":"line","description":"Line Out","availability":"not available"}]},
          {"name":"bluez.1","description":"WH-1000XM4","ports":[{"name":"headset","description":"Headset","availability":"available"}],"active_port":"headset"},
          {"name":"drg.equalizer","description":"Equalizer","ports":[],"active_port":null},
          {"name":"alsa.analog.monitor","description":"Monitor of Built-in Audio","ports":[],"active_port":null}]"#;
        let d = parse(json, "alsa.analog", false);
        let labels: Vec<_> = d.iter().map(|d| (d.label.as_str(), d.in_use)).collect();
        assert_eq!(labels, [("Speakers · Built-in Audio", false), ("Headphones · Built-in Audio", true), ("Headset · WH-1000XM4", false)]);
        assert!(parse("", "x", true).is_empty());
    }
}

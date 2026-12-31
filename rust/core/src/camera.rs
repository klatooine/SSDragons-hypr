//! The webcam: its switch (system/camera.sh) and who is looking through it.

use std::{
    collections::HashMap,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde_json::Value;

use crate::{Failure, Res};

/// What there is to know about the cameras of this computer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Camera {
    pub on: bool,
    /// The applications that have it open.
    pub users: Vec<String>,
}

/// `None`: there is no camera.
pub fn look() -> Option<Camera> {
    look_at(Path::new("/"), || Command::new("pw-dump").stdin(Stdio::null()).stderr(Stdio::null()).output().ok().map(|o| o.stdout))
}

fn look_at(root: &Path, streams: impl Fn() -> Option<Vec<u8>>) -> Option<Camera> {
    fs::read_dir(root.join("sys/class/video4linux")).ok()?.flatten().find(|e| is_camera(&e.file_name().to_string_lossy()))?;
    // Without its rule there is no switch: an installation that was left halfway.
    let on = !root.join("etc/udev/rules.d/72-drg-camera.rules").exists() || root.join("run/drg-camera/on").exists();
    let mut users = Vec::new();
    for pid in holders(&root.join("proc")) {
        let name = name_of(&root.join("proc"), pid);
        if name == "pipewire" || name == "wireplumber" {
            // It hands the camera over to others: they are the ones that matter.
            let found = streams().map(|s| through_pipewire(&s)).unwrap_or_default();
            users.extend(if found.is_empty() { vec!["PipeWire".to_owned()] } else { found });
        } else {
            users.push(name);
        }
    }
    users.sort();
    users.dedup();
    Some(Camera { on, users })
}

/// The webcam of the Macs from 2013 to 2017 does not show up until its driver is there.
pub fn waits_for_driver() -> bool {
    waits_at(Path::new("/"))
}

fn waits_at(root: &Path) -> bool {
    let is = |dir: &Path, file: &str, value: &str| fs::read_to_string(dir.join(file)).is_ok_and(|t| t.trim() == value);
    let there = fs::read_dir(root.join("sys/bus/pci/devices")).into_iter().flatten().flatten().any(|d| is(&d.path(), "vendor", "0x14e4") && is(&d.path(), "device", "0x1570"));
    there && look_at(root, || None).is_none()
}

fn is_camera(node: &str) -> bool {
    node.strip_prefix("video").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The processes of this person with a camera open. Those of others do not let anyone look.
fn holders(proc: &Path) -> Vec<u32> {
    let mine = fs::metadata(proc.join("self")).map(|m| m.uid()).ok();
    let holds = |dir: &PathBuf| {
        fs::read_dir(dir.join("fd")).into_iter().flatten().flatten().any(|f| fs::read_link(f.path()).is_ok_and(|to| to.to_str().and_then(|t| t.strip_prefix("/dev/")).is_some_and(is_camera)))
    };
    fs::read_dir(proc)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| mine.is_none() || e.metadata().ok().map(|m| m.uid()) == mine)
        .filter_map(|e| Some((e.file_name().to_str()?.parse().ok()?, e.path())))
        .filter(|(_, dir)| holds(dir))
        .map(|(pid, _)| pid)
        .collect()
}

/// The name of a program, as the person knows it.
fn name_of(proc: &Path, pid: u32) -> String {
    let words = |pid: u32| fs::read(proc.join(pid.to_string()).join("cmdline")).map(|c| c.split(|b| *b == 0).map(|w| String::from_utf8_lossy(w).into_owned()).collect::<Vec<_>>()).unwrap_or_default();
    let parent = |pid: u32| fs::read_to_string(proc.join(pid.to_string()).join("stat")).ok()?.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse::<u32>().ok();
    // The windows of system/webapp.py are Python, and a helper of theirs opens the camera.
    let mut at = Some(pid);
    for _ in 0..8 {
        let Some(p) = at.filter(|p| *p > 1) else { break };
        let words = words(p);
        if let Some(n) = words.iter().position(|w| w.ends_with("/drg-web") || w == "drg-web") && let Some(app) = words.get(n + 1) {
            return match app.as_str() {
                "whatsapp" => "WhatsApp".into(),
                "telegram" => "Telegram".into(),
                other => other.to_owned(),
            };
        }
        at = parent(p);
    }
    let dir = proc.join(pid.to_string());
    let program = fs::read_link(dir.join("exe")).ok().and_then(|e| Some(e.file_name()?.to_string_lossy().trim_end_matches(" (deleted)").to_owned()));
    // These run the programs of others.
    let program = program.filter(|p| p != "electron" && !p.starts_with("python"));
    program.or_else(|| Some(fs::read_to_string(dir.join("comm")).ok()?.trim().to_owned())).unwrap_or_else(|| "?".into())
}

/// Who receives the picture of a camera, from what `pw-dump` tells. A shared screen travels
/// the same way, and is not a camera.
fn through_pipewire(dump: &[u8]) -> Vec<String> {
    let Ok(Value::Array(all)) = serde_json::from_slice(dump) else { return Vec::new() };
    let of = |kind: &str| -> HashMap<u64, &Value> { all.iter().filter(|o| o["type"].as_str().is_some_and(|t| t.ends_with(kind))).filter_map(|o| Some((o["id"].as_u64()?, &o["info"]))).collect() };
    let (nodes, clients, links) = (of(":Node"), of(":Client"), of(":Link"));
    let is_camera = |id: &Value| {
        let props = id.as_u64().and_then(|id| nodes.get(&id)).map(|n| &n["props"]);
        props.is_some_and(|p| p["media.class"] == "Video/Source" && (p["media.role"] == "Camera" || matches!(p["device.api"].as_str(), Some("v4l2" | "libcamera"))))
    };
    let name = |id: &Value| {
        let props = &nodes.get(&id.as_u64()?)?["props"];
        let client = props["client.id"].as_u64().and_then(|c| clients.get(&c)).map(|c| &c["props"]);
        let known = |p: &Value| p["application.name"].as_str().map(str::to_owned);
        known(props).or_else(|| client.and_then(known)).or_else(|| props["node.name"].as_str().map(str::to_owned))
    };
    links.values().filter(|l| is_camera(&l["output-node-id"])).filter_map(|l| name(&l["input-node-id"])).collect()
}

/// Asks systemd, which asks nobody if it is whoever sits at the computer: system/drg.rules.
pub fn switch(on: bool) -> Res<()> {
    let r = Command::new("systemctl").args([if on { "start" } else { "stop" }, "drg-camera.service"]).stdin(Stdio::null()).output().map_err(|e| Failure(format!("Cannot open systemctl: {e}")))?;
    if r.status.success() { Ok(()) } else { Err(Failure(format!("The camera did not change. {}", String::from_utf8_lossy(&r.stderr).trim()))) }
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::symlink, path::Path};

    use super::{Camera, look_at, through_pipewire, waits_at};

    fn process(root: &Path, pid: u32, parent: u32, exe: &str, cmdline: &str, open: &str) {
        let dir = root.join(format!("proc/{pid}"));
        fs::create_dir_all(dir.join("fd")).unwrap();
        fs::write(dir.join("stat"), format!("{pid} (a (b) c) S {parent} 1 1")).unwrap();
        fs::write(dir.join("comm"), "helper\n").unwrap();
        fs::write(dir.join("cmdline"), cmdline.replace(' ', "\0")).unwrap();
        symlink(exe, dir.join("exe")).unwrap();
        symlink("/dev/null", dir.join("fd/0")).unwrap();
        symlink(open, dir.join("fd/7")).unwrap();
    }

    #[test]
    fn who_is_looking() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        let look = || look_at(r, || None);
        fs::create_dir_all(r.join("sys/class/video4linux")).unwrap();
        assert_eq!(look(), None, "no camera");
        fs::create_dir_all(r.join("sys/class/video4linux/v4l-subdev0")).unwrap();
        assert_eq!(look(), None, "a part of one is not one");
        fs::create_dir_all(r.join("sys/class/video4linux/video0")).unwrap();
        assert_eq!(look(), Some(Camera { on: true, users: vec![] }), "without the rule nothing closes it");
        fs::create_dir_all(r.join("etc/udev/rules.d")).unwrap();
        fs::write(r.join("etc/udev/rules.d/72-drg-camera.rules"), "").unwrap();
        assert!(!look().unwrap().on);
        fs::create_dir_all(r.join("run/drg-camera")).unwrap();
        fs::write(r.join("run/drg-camera/on"), "").unwrap();

        process(r, 20, 1, "/usr/bin/python3.14", "python3 /usr/local/bin/drg-web whatsapp", "/dev/shm/x");
        process(r, 21, 20, "/usr/lib/qt6/QtWebEngineProcess", "QtWebEngineProcess --type=utility", "/dev/video0");
        process(r, 30, 1, "/opt/discord/Discord", "Discord", "/dev/video0");
        process(r, 31, 1, "/usr/lib/electron39/electron", "electron", "/dev/video1");
        process(r, 40, 1, "/usr/bin/kitty", "kitty", "/dev/videos");
        assert_eq!(look().unwrap(), Camera { on: true, users: vec!["Discord".into(), "WhatsApp".into(), "helper".into()] });

        process(r, 50, 1, "/usr/bin/pipewire", "pipewire", "/dev/video0");
        assert!(look().unwrap().users.contains(&"PipeWire".to_owned()), "somebody, though it does not say who");
    }

    #[test]
    fn a_mac_without_its_driver() {
        let d = tempfile::tempdir().unwrap();
        let card = d.path().join("sys/bus/pci/devices/0000:02:00.0");
        fs::create_dir_all(&card).unwrap();
        fs::write(card.join("vendor"), "0x14e4\n").unwrap();
        fs::write(card.join("device"), "0x43ba\n").unwrap();
        assert!(!waits_at(d.path()), "that is its Wi-Fi");
        fs::write(card.join("device"), "0x1570\n").unwrap();
        assert!(waits_at(d.path()));
        fs::create_dir_all(d.path().join("sys/class/video4linux/video0")).unwrap();
        assert!(!waits_at(d.path()));
    }

    #[test]
    fn a_shared_screen_is_not_a_camera() {
        let node = |id: u32, props: &str| format!(r#"{{"id":{id},"type":"PipeWire:Interface:Node","info":{{"props":{{{props}}}}}}}"#);
        let link = |from: u32, to: u32| format!(r#"{{"id":{},"type":"PipeWire:Interface:Link","info":{{"output-node-id":{from},"input-node-id":{to}}}}}"#, from * 100 + to);
        let all = [
            node(1, r#""media.class":"Video/Source","device.api":"v4l2""#),
            node(2, r#""media.class":"Video/Source","node.name":"xdph-streaming""#),
            node(3, r#""media.class":"Stream/Input/Video","client.id":9"#),
            node(4, r#""media.class":"Stream/Input/Video","application.name":"OBS""#),
            r#"{"id":9,"type":"PipeWire:Interface:Client","info":{"props":{"application.name":"Firefox"}}}"#.to_owned(),
            link(1, 3),
            link(2, 4),
        ];
        assert_eq!(through_pipewire(format!("[{}]", all.join(",")).as_bytes()), ["Firefox"]);
        assert!(through_pipewire(b"nothing").is_empty());
    }
}

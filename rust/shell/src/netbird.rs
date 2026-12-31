//! NetBird, the private network, through its own command.

use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use iced::futures::Stream;
use serde::Deserialize;

use crate::feeds::worker;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Off,
    /// The first time, or when the session has expired.
    NeedsLogin,
    Connecting,
    On,
    /// Its service is not running.
    NoService,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Netbird {
    pub state: State,
    pub ip: String,
    pub name: String,
    pub peers: Vec<Peer>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peer {
    pub name: String,
    pub ip: String,
    pub connected: bool,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Raw {
    daemon_status: String,
    netbird_ip: String,
    fqdn: String,
    management: RawLink,
    peers: RawPeers,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawLink {
    connected: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawPeers {
    details: Option<Vec<RawPeer>>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawPeer {
    fqdn: String,
    netbird_ip: String,
    status: String,
}

/// For the bar, without running anything: whether it is connected, if it is installed.
pub fn is_on() -> Option<bool> {
    Path::new("/usr/bin/netbird").exists().then(|| Path::new("/sys/class/net/wt0").exists())
}

fn parse(text: &str) -> Netbird {
    // When it wants a login it answers in words, even if asked for JSON.
    let from_words = |t: &str| match t {
        t if ["NeedsLogin", "LoginFailed", "SessionExpired"].iter().any(|w| t.contains(w)) => State::NeedsLogin,
        t if t.contains("Connecting") => State::Connecting,
        _ => State::Off,
    };
    let Some(raw) = text.find('{').and_then(|i| serde_json::from_str::<Raw>(&text[i..]).ok()) else {
        return Netbird { state: from_words(text), ..Netbird::default() };
    };
    let state = match raw.daemon_status.as_str() {
        "Connected" => State::On,
        // Older versions do not say it.
        "" if raw.management.connected => State::On,
        other => from_words(other),
    };
    let mut peers: Vec<Peer> = raw.peers.details.unwrap_or_default().into_iter().map(|p| Peer { name: p.fqdn.split('.').next().unwrap_or_default().to_owned(), ip: p.netbird_ip, connected: p.status == "Connected" }).collect();
    peers.sort_by(|a, b| (b.connected, &a.name).cmp(&(a.connected, &b.name)));
    Netbird { state, ip: raw.netbird_ip.split('/').next().unwrap_or_default().to_owned(), name: raw.fqdn, peers }
}

/// Arch runs one service per profile, `netbird@main`, each with its own socket.
/// Without one there, it is wherever NetBird looks by itself.
fn command(args: &[&str]) -> Command {
    let sockets = fs::read_dir("/run/netbird").into_iter().flatten().flatten().map(|e| e.path());
    let socket = sockets.filter(|p| p.extension().is_some_and(|e| e == "sock")).min();
    let mut c = Command::new("netbird");
    c.args(args).stdin(Stdio::null());
    if let Some(s) = socket {
        c.arg("--daemon-addr").arg(format!("unix://{}", s.display()));
    }
    c
}

fn look() -> Netbird {
    match command(&["status", "--json"]).output() {
        Ok(r) if r.status.success() => parse(&String::from_utf8_lossy(&r.stdout)),
        _ => Netbird { state: State::NoService, ..Netbird::default() },
    }
}

pub fn watch() -> impl Stream<Item = Netbird> {
    worker("netbird", |emit| {
        while emit(look()) {
            thread::sleep(Duration::from_secs(2));
        }
    })
}

/// Connects or disconnects, and waits. The first time it opens the browser to log in.
/// The error is what NetBird said.
pub fn turn(on: bool) -> Result<(), String> {
    let r = command(&[if on { "up" } else { "down" }]).output().map_err(|e| e.to_string())?;
    if r.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&r.stderr);
    Err(said.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or_default().chars().take(160).collect())
}

#[cfg(test)]
mod tests {
    use super::{State, parse};

    #[test]
    fn states() {
        let on = parse(r#"{"peers":{"total":2,"connected":1,"details":[{"fqdn":"b.netbird.cloud","netbirdIp":"100.64.0.3","status":"Idle"},{"fqdn":"nas.netbird.cloud","netbirdIp":"100.64.0.2","status":"Connected"}]},"daemonStatus":"Connected","management":{"connected":true},"netbirdIp":"100.64.0.1/16","fqdn":"mac.netbird.cloud"}"#);
        assert_eq!((on.state, on.ip.as_str(), on.peers.len()), (State::On, "100.64.0.1", 2));
        assert_eq!((on.peers[0].name.as_str(), on.peers[0].connected), ("nas", true));
        assert_eq!(parse("Daemon status: NeedsLogin\n\nRun UP command to log in with SSO").state, State::NeedsLogin);
        assert_eq!(parse(r#"{"daemonStatus":"Idle","peers":{"details":null}}"#).state, State::Off);
    }
}

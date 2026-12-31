//! What is playing, in any player.

use std::{thread, time::Duration};

use iced::futures::Stream;
use zbus::{
    blocking::{Connection, Proxy},
    zvariant::{OwnedValue, Value},
};

use crate::feeds::{quick, worker};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    who: String,
}

fn proxy<'a>(c: &Connection, who: &'a str) -> zbus::Result<Proxy<'a>> {
    quick(c, who, "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player")
}

fn look(c: &Connection) -> Option<NowPlaying> {
    let names: Vec<String> = quick(c, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus").ok()?.call("ListNames", &()).ok()?;
    let mut best: Option<NowPlaying> = None;
    for n in names.iter().filter(|n| n.starts_with("org.mpris.MediaPlayer2.")) {
        let Ok(p) = proxy(c, n) else { continue };
        let Ok(state) = p.get_property::<String>("PlaybackStatus") else { continue };
        if state == "Stopped" {
            continue;
        }
        let data: std::collections::HashMap<String, OwnedValue> = p.get_property("Metadata").unwrap_or_default();
        let text = |k: &str| match data.get(k).map(|v| &**v) {
            Some(Value::Str(s)) => s.to_string(),
            Some(Value::Array(a)) => a.iter().filter_map(|v| if let Value::Str(s) = v { Some(s.to_string()) } else { None }).collect::<Vec<_>>().join(", "),
            _ => String::new(),
        };
        let s = NowPlaying { title: text("xesam:title"), artist: text("xesam:artist"), playing: state == "Playing", who: n.to_string() };
        // The one that is playing wins; if none is, a paused one.
        if best.as_ref().is_none_or(|m| s.playing && !m.playing) {
            best = Some(s);
        }
    }
    best
}

pub fn watch() -> impl Stream<Item = Option<NowPlaying>> {
    worker("music", |emit| {
        let Ok(c) = Connection::session() else { return };
        let mut before = None;
        loop {
            let now = look(&c);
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

/// `PlayPause`, `Next` or `Previous`.
pub fn send_command(s: &NowPlaying, what: &'static str) {
    let who = s.who.clone();
    thread::spawn(move || {
        let c = Connection::session()?;
        proxy(&c, &who)?.call_method(what, &()).map(|_| ())
    });
}

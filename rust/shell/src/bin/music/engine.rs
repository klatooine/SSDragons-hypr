//! The part that sounds: system/music.py, with Apple's page inside. Orders go to it and its
//! news come back, a line of JSON each.

use std::{
    env,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};

use iced::futures::Stream;
use serde::{Deserialize, Serialize};
use shell::feeds::worker;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// One of those waiting to play.
    Queue,
    Song,
    Album,
    Playlist,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Entry {
    pub kind: Kind,
    pub id: String,
    pub title: String,
    pub artist: String,
    /// In seconds. Zero: it is not known, or it has none.
    pub length: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art: String,
    pub length: f32,
    /// Only a piece of it, for who is not subscribed.
    #[serde(default)]
    pub preview: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shelf {
    Playlists,
    Albums,
    Search,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "k", rename_all = "lowercase")]
pub enum News {
    /// The page is there and can play.
    Ready,
    Signed { yes: bool },
    /// Whether it can open the protected songs.
    Protected { yes: bool },
    State { playing: bool, loading: bool, paused: bool, bitrate: f32 },
    Track { track: Option<Track> },
    Time { at: u32 },
    Queue { items: Vec<Entry>, at: i32 },
    Modes { shuffle: bool, repeat: u8, volume: f32 },
    /// A piece of a list. The first one takes the place of what there was.
    List { list: Shelf, first: bool, more: bool, items: Vec<Entry> },
    Failed { order: String, why: String },
    Offline,
    Lost,
    /// Python has no web engine.
    Missing,
    /// It closed. It starts again on its own.
    #[serde(skip)]
    Gone,
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Order {
    Play,
    Pause,
    Toggle,
    Stop,
    Next,
    Previous,
    Seek { to: f32 },
    Volume { to: f32 },
    Shuffle { on: bool },
    Repeat { mode: u8 },
    Jump { to: usize },
    Playlists,
    Albums,
    Search { term: String },
    Songs { ids: Vec<String>, at: usize },
    Open { kind: Kind, id: String },
    /// Apple's page, in its own window.
    Show,
    /// The same, until it is done.
    #[serde(rename = "sign in")]
    SignIn,
    Quit,
}

static PIPE: Mutex<Option<ChildStdin>> = Mutex::new(None);

/// While it is not there, orders are lost: what it will find is not what was asked about.
pub fn send(order: &Order) {
    let Ok(mut line) = serde_json::to_string(order) else { return };
    line.push('\n');
    if let Some(pipe) = PIPE.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        // If it closed, the other end says so.
        let _ = pipe.write_all(line.as_bytes());
    }
}

fn start() -> Option<Child> {
    let program = env::var_os("DRG_MUSIC_ENGINE").unwrap_or_else(|| "drg-music-engine".into());
    Command::new(program).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().inspect_err(|e| eprintln!("drg-music-engine: {e}")).ok()
}

pub fn watch() -> impl Stream<Item = News> {
    worker("engine", |emit| {
        loop {
            let Some(mut child) = start() else {
                emit(News::Missing);
                return;
            };
            *PIPE.lock().unwrap_or_else(PoisonError::into_inner) = child.stdin.take();
            let lines = BufReader::new(child.stdout.take().expect("it was asked for")).lines().map_while(Result::ok);
            let mut missing = false;
            for news in lines.filter_map(|l| serde_json::from_str::<News>(&l).ok()) {
                missing |= news == News::Missing;
                if !emit(news) {
                    return;
                }
            }
            *PIPE.lock().unwrap_or_else(PoisonError::into_inner) = None;
            let _ = child.wait();
            if missing || !emit(News::Gone) {
                return;
            }
            thread::sleep(Duration::from_secs(3));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{Kind, News, Order, Shelf};

    #[test]
    fn what_the_engine_says() {
        let news = |s: &str| serde_json::from_str::<News>(s).unwrap();
        assert_eq!(news(r#"{"k":"signed","yes":true}"#), News::Signed { yes: true });
        assert_eq!(news(r#"{"k":"track","track":null}"#), News::Track { track: None });
        assert_eq!(news(r#"{"k":"missing","what":"PyQt6"}"#), News::Missing);
        assert_eq!(news(r#"{"k":"from tomorrow","x":1}"#), News::Other);
        let News::List { list: Shelf::Search, items, .. } = news(r#"{"k":"list","list":"search","first":true,"more":false,"items":[{"kind":"album","id":"1","title":"a","artist":"","length":0}]}"#) else { panic!() };
        assert_eq!((items[0].kind, items[0].id.as_str()), (Kind::Album, "1"));
    }

    #[test]
    fn what_it_is_told() {
        let text = |o: Order| serde_json::to_string(&o).unwrap();
        assert_eq!(text(Order::SignIn), r#"{"do":"sign in"}"#);
        assert_eq!(text(Order::Open { kind: Kind::Playlist, id: "p.1".into() }), r#"{"do":"open","kind":"playlist","id":"p.1"}"#);
        // A line each, whatever is written.
        assert!(!text(Order::Search { term: "a\nb".into() }).contains('\n'));
    }
}

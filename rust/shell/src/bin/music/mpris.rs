//! The way any desktop asks a player what it plays: the sound panel, the media keys and
//! `playerctl` go through here.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError, mpsc},
    thread,
};

use drg_core::apply::tell;
use iced::futures::executor::block_on;
use zbus::{
    blocking::connection::Builder,
    interface,
    object_server::SignalEmitter,
    zvariant::{ObjectPath, Value},
};

use crate::engine::{Order, Track, send};

const PATH: &str = "/org/mpris/MediaPlayer2";
const NAME: &str = "org.mpris.MediaPlayer2.drg_music";

/// What is told.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Now {
    pub track: Option<Track>,
    pub playing: bool,
    pub at: u32,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: u8,
}

struct Root;

#[interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {
        let _ = tell("music", "show");
    }
    fn quit(&self) {
        let _ = tell("music", "quit");
    }
    #[zbus(property)]
    fn can_quit(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn identity(&self) -> &str {
        "Apple Music"
    }
    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        "drg-music"
    }
    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        vec![]
    }
    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        vec![]
    }
}

struct Player(Now);

/// The object path of a track, which only takes letters and numbers.
fn track_path(t: Option<&Track>) -> ObjectPath<'static> {
    let id: String = t.iter().flat_map(|t| t.id.chars()).map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let id = if id.is_empty() { "none".to_owned() } else { id };
    ObjectPath::try_from(format!("/com/ssdragons/drg/music/{id}")).expect("only letters and numbers")
}

const SECOND: i64 = 1_000_000;

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn next(&self) {
        send(&Order::Next);
    }
    fn previous(&self) {
        send(&Order::Previous);
    }
    fn pause(&self) {
        send(&Order::Pause);
    }
    fn play_pause(&self) {
        send(&Order::Toggle);
    }
    fn stop(&self) {
        send(&Order::Stop);
    }
    fn play(&self) {
        send(&Order::Play);
    }
    fn seek(&self, by: i64) {
        send(&Order::Seek { to: (self.0.at as f32 + by as f32 / SECOND as f32).max(0.0) });
    }
    fn set_position(&self, track: ObjectPath<'_>, to: i64) {
        // For a track that is over, it is late.
        if to >= 0 && track == track_path(self.0.track.as_ref()) {
            send(&Order::Seek { to: to as f32 / SECOND as f32 });
        }
    }
    fn open_uri(&self, _uri: &str) {}
    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> &str {
        match (&self.0.track, self.0.playing) {
            (None, _) => "Stopped",
            (_, true) => "Playing",
            (_, false) => "Paused",
        }
    }
    #[zbus(property)]
    fn loop_status(&self) -> &str {
        match self.0.repeat {
            1 => "Track",
            2 => "Playlist",
            _ => "None",
        }
    }
    #[zbus(property)]
    fn set_loop_status(&self, how: &str) {
        send(&Order::Repeat { mode: match how { "Track" => 1, "Playlist" => 2, _ => 0 } });
    }
    #[zbus(property)]
    fn shuffle(&self) -> bool {
        self.0.shuffle
    }
    #[zbus(property)]
    fn set_shuffle(&self, on: bool) {
        send(&Order::Shuffle { on });
    }
    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<&str, Value<'_>> {
        let mut all = HashMap::from([("mpris:trackid", Value::from(track_path(self.0.track.as_ref())))]);
        if let Some(t) = &self.0.track {
            all.insert("xesam:title", t.title.as_str().into());
            all.insert("xesam:artist", vec![t.artist.as_str()].into());
            all.insert("xesam:album", t.album.as_str().into());
            all.insert("mpris:length", ((t.length * SECOND as f32) as i64).into());
            if t.art.starts_with("https://") {
                all.insert("mpris:artUrl", t.art.as_str().into());
            }
        }
        all
    }
    #[zbus(property)]
    fn volume(&self) -> f64 {
        f64::from(self.0.volume)
    }
    #[zbus(property)]
    fn set_volume(&self, to: f64) {
        send(&Order::Volume { to: to.clamp(0.0, 1.0) as f32 });
    }
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        i64::from(self.0.at) * SECOND
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.0.track.is_some()
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.0.track.is_some()
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        self.0.track.is_some()
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        self.0.track.is_some()
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        self.0.track.is_some()
    }
    #[zbus(property(emits_changed_signal = "const"))]
    fn can_control(&self) -> bool {
        true
    }
}

static NEWS: Mutex<Option<mpsc::Sender<Now>>> = Mutex::new(None);

/// Without D-Bus it plays all the same.
pub fn start() {
    let (tx, rx) = mpsc::channel::<Now>();
    *NEWS.lock().unwrap_or_else(PoisonError::into_inner) = Some(tx);
    thread::spawn(move || {
        if let Err(e) = serve(&rx) {
            eprintln!("MPRIS: {e}");
        }
    });
}

pub fn put(now: Now) {
    if let Some(tx) = NEWS.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
        let _ = tx.send(now);
    }
}

fn serve(news: &mpsc::Receiver<Now>) -> zbus::Result<()> {
    let bus = Builder::session()?.name(NAME)?.serve_at(PATH, Root)?.serve_at(PATH, Player(Now::default()))?.build()?;
    let player = bus.object_server().interface::<_, Player>(PATH)?;
    for now in news {
        let before = std::mem::replace(&mut player.get_mut().0, now);
        let (p, to) = (player.get(), player.signal_emitter());
        let now = &p.0;
        block_on(async {
            if before.track != now.track {
                p.metadata_changed(to).await?;
            }
            if before.track.is_some() != now.track.is_some() {
                p.can_play_changed(to).await?;
                p.can_pause_changed(to).await?;
                p.can_seek_changed(to).await?;
                p.can_go_next_changed(to).await?;
                p.can_go_previous_changed(to).await?;
            }
            if (before.playing, before.track.is_some()) != (now.playing, now.track.is_some()) {
                p.playback_status_changed(to).await?;
            }
            if before.volume != now.volume {
                p.volume_changed(to).await?;
            }
            if before.shuffle != now.shuffle {
                p.shuffle_changed(to).await?;
            }
            if before.repeat != now.repeat {
                p.loop_status_changed(to).await?;
            }
            // Only a jump is told. That it goes by is known.
            if now.at.abs_diff(before.at) > 2 && before.track == now.track {
                Player::seeked(to, i64::from(now.at) * SECOND).await?;
            }
            zbus::Result::Ok(())
        })?;
    }
    Ok(())
}

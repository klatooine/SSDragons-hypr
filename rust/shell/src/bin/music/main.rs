//! A player for Apple Music that looks like the ones of the nineties, in the colors of the
//! theme. This is the window; what sounds is system/music.py.
//!
//! `drg-music` opens it. Once open, the same order hides it and brings it back, and the music
//! goes on meanwhile.

mod engine;
mod face;
mod mpris;
mod spectrum;

use std::{
    process::{Command, ExitCode, Stdio},
    thread,
    time::{Duration, Instant},
};

use drg_core::{
    Failure, Res,
    apply::{self, tell},
    equalizer::{self, Equalizer, Gains, MOST},
    i18n::t,
    paths::{self, Paths},
    settings as prefs,
};
use iced::{
    Background, Border, Color, Element, Event, Font, Length, Padding, Size, Subscription, Task, event, keyboard,
    keyboard::key::Named,
    widget::{Stack, canvas::{Cache, Canvas}, container, operation, text_input},
    window,
};
use serde::{Deserialize, Serialize};
use shell::{feeds, latest::Latest, look::Look};

use engine::{Entry, News, Order, Shelf, Track, send};
use face::{Face, Zone};
use spectrum::{BARS, Levels};

const NAME: &str = "drg-music";
const FIELD: &str = "search";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Queue,
    Playlists,
    Albums,
    Search,
}

impl Tab {
    const ALL: [Self; 4] = [Self::Queue, Self::Playlists, Self::Albums, Self::Search];

    fn name(self) -> &'static str {
        match self {
            Self::Queue => t("Queue"),
            Self::Playlists => t("Playlists"),
            Self::Albums => t("Albums"),
            Self::Search => t("Search"),
        }
    }
}

/// How it was left, for the next time.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Kept {
    volume: f32,
    /// Which pieces are open.
    equalizer: bool,
    list: bool,
    /// The time counts down.
    left: bool,
}

impl Default for Kept {
    fn default() -> Self {
        Self { volume: 0.8, equalizer: true, list: true, left: false }
    }
}

impl Kept {
    fn load(paths: &Paths) -> Self {
        let text = std::fs::read_to_string(paths.state.join("music.json")).unwrap_or_default();
        let kept: Self = serde_json::from_str(&text).unwrap_or_default();
        Self { volume: kept.volume.clamp(0.0, 1.0), ..kept }
    }

    fn save(&self, paths: &Paths) {
        static SAVE: Latest<(Paths, Kept)> = Latest::new();
        SAVE.run((paths.clone(), self.clone()), |(paths, kept)| {
            let text = serde_json::to_string(&kept).unwrap_or_default();
            if let Err(e) = paths::write_file(&paths.state.join("music.json"), &text) {
                eprintln!("{e}");
            }
        });
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    News(News),
    /// From `drg-music`, `drg apply` or the sound panel.
    Told(String),
    Levels(Levels),
    /// The name of the song moves one letter.
    Step,
    Press(Zone),
    Drag(Zone, f32),
    Drop(Zone),
    /// Opens a row.
    Start(usize),
    /// Lines up, or down if it is negative.
    Roll(f32),
    Louder(f32),
    Typed(String),
    Submit,
    Key(keyboard::Key, bool),
    Closed(window::Id),
    /// Whether the window is in the workspace in view.
    Here(bool),
    /// How big the window is, a moment after asking for another size.
    Sized(Size),
    Nothing,
}

pub struct App {
    paths: Paths,
    look: Look,
    mono: &'static str,
    window: Option<window::Id>,
    chrome: Cache,
    kept: Kept,
    tab: Tab,
    queue: Vec<Entry>,
    current: Option<usize>,
    /// The lists of the library and what was found. `None`: not asked for.
    playlists: Option<Vec<Entry>>,
    albums: Option<Vec<Entry>>,
    found: Option<Vec<Entry>>,
    /// More of this one is on its way.
    waiting: Option<Shelf>,
    words: String,
    chosen: Option<usize>,
    scroll: usize,
    rolled: f32,
    ready: bool,
    signed: bool,
    /// What does not let it work, if anything.
    broken: Option<[&'static str; 2]>,
    track: Option<Track>,
    playing: bool,
    paused: bool,
    loading: bool,
    bitrate: f32,
    at: u32,
    shuffle: bool,
    repeat: u8,
    seeking: Option<f32>,
    bars: Levels,
    peaks: Levels,
    step: usize,
    notice: Option<(String, Instant)>,
}

impl App {
    fn new(paths: Paths, look: Look) -> Self {
        Self {
            kept: Kept::load(&paths),
            mono: look.mono(),
            paths,
            look,
            window: None,
            chrome: Cache::new(),
            tab: Tab::Queue,
            queue: Vec::new(),
            current: None,
            playlists: None,
            albums: None,
            found: None,
            waiting: None,
            words: String::new(),
            chosen: None,
            scroll: 0,
            rolled: 0.0,
            ready: false,
            signed: false,
            broken: None,
            track: None,
            playing: false,
            paused: false,
            loading: false,
            bitrate: 0.0,
            at: 0,
            shuffle: false,
            repeat: 0,
            seeking: None,
            bars: [0.0; BARS],
            peaks: [0.0; BARS],
            step: 0,
            notice: None,
        }
    }

    fn length(&self) -> f32 {
        self.track.as_ref().map_or(0.0, |t| t.length)
    }

    fn shown(&self) -> &[Entry] {
        match self.tab {
            Tab::Queue => &self.queue,
            Tab::Playlists => self.playlists.as_deref().unwrap_or_default(),
            Tab::Albums => self.albums.as_deref().unwrap_or_default(),
            Tab::Search => self.found.as_deref().unwrap_or_default(),
        }
    }

    fn is_current(&self, n: usize, e: &Entry) -> bool {
        match self.tab {
            Tab::Queue => self.current == Some(n),
            _ => e.kind == engine::Kind::Song && self.track.as_ref().is_some_and(|t| t.id == e.id),
        }
    }

    fn asks_to_sign_in(&self) -> bool {
        self.ready && !self.signed && self.broken.is_none()
    }

    /// Why there is no list.
    fn blocked(&self) -> Option<[&'static str; 2]> {
        if let Some(why) = self.broken {
            return Some(why);
        }
        if !self.ready {
            return Some([t("Connecting to Apple Music…"), ""]);
        }
        (!self.signed).then(|| [t("Sign in with your Apple account to hear your music."), t("You do it once, in Apple's own page.")])
    }

    /// What an empty list says.
    fn empty(&self) -> &'static str {
        let (shelf, asked) = match self.tab {
            Tab::Queue if self.loading => return t("Loading…"),
            Tab::Queue => return t("Nothing is waiting. Choose a playlist or search."),
            Tab::Playlists => (Shelf::Playlists, self.playlists.is_some()),
            Tab::Albums => (Shelf::Albums, self.albums.is_some()),
            Tab::Search if self.found.is_none() && self.waiting.is_none() => return t("Write a song, an album or an artist, and press Enter."),
            Tab::Search => (Shelf::Search, self.found.is_some()),
        };
        if self.waiting == Some(shelf) || !asked { t("Loading…") } else { t("There is nothing here.") }
    }

    /// What goes where the name of the song does, as much as fits.
    fn sign(&self) -> String {
        let all = self.sign_text();
        let letters: Vec<char> = all.chars().collect();
        if letters.len() <= face::SIGN_ROOM {
            return all;
        }
        const GAP: &str = "  ***  ";
        let round: Vec<char> = letters.into_iter().chain(GAP.chars()).collect();
        round.iter().cycle().skip(self.step % round.len()).take(face::SIGN_ROOM + 1).collect()
    }

    fn sign_text(&self) -> String {
        if let Some((n, _)) = &self.notice {
            return n.clone();
        }
        match &self.track {
            Some(track) if track.artist.is_empty() => track.title.clone(),
            Some(track) => format!("{} - {}", track.artist, track.title),
            None if self.broken.is_some() => t("It cannot play").to_owned(),
            None if !self.ready => t("Connecting to Apple Music…").to_owned(),
            None => "Apple Music".to_owned(),
        }
    }

    fn sign_moves(&self) -> bool {
        self.window.is_some() && (self.playing || self.notice.is_some()) && self.sign_text().chars().count() > face::SIGN_ROOM
    }

    fn say(&mut self, what: impl Into<String>) {
        (self.notice, self.step) = (Some((what.into(), Instant::now())), 0);
    }

    fn listens(&self) -> bool {
        self.window.is_some() && self.playing
    }

    fn roll_to(&mut self, n: usize) {
        self.scroll = n.min(self.shown().len().saturating_sub(face::fit(self)));
    }

    /// Scrolls as little as it takes to have it in view.
    fn show_row(&mut self, n: usize) {
        let fit = face::fit(self).max(1);
        if n < self.scroll {
            self.roll_to(n);
        } else if n >= self.scroll + fit {
            self.roll_to(n + 1 - fit);
        }
    }

    fn go(&mut self, tab: Tab) -> Task<Message> {
        (self.tab, self.chosen, self.scroll) = (tab, None, 0);
        match tab {
            Tab::Playlists if self.playlists.is_none() => self.ask(Shelf::Playlists, &Order::Playlists),
            Tab::Albums if self.albums.is_none() => self.ask(Shelf::Albums, &Order::Albums),
            Tab::Queue => {
                if let Some(n) = self.current {
                    self.show_row(n);
                }
            }
            _ => {}
        }
        if tab == Tab::Search { operation::focus(FIELD) } else { Task::none() }
    }

    fn ask(&mut self, shelf: Shelf, order: &Order) {
        if self.ready && self.signed {
            self.waiting = Some(shelf);
            send(order);
        }
    }
}

fn main() -> ExitCode {
    let order = std::env::args().nth(1).unwrap_or_else(|| "toggle".into());
    if !matches!(order.as_str(), "toggle" | "show" | "hide" | "quit") {
        eprintln!("drg-music [toggle|show|hide|quit]");
        return ExitCode::from(2);
    }
    // The one that is already open does it.
    if tell("music", &order).is_ok() || matches!(order.as_str(), "hide" | "quit") {
        return ExitCode::SUCCESS;
    }
    match prepare().and_then(|(r, l)| open(r, l).map_err(|e| Failure(format!("Cannot open the player: {e}")))) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn prepare() -> Res<(Paths, Look)> {
    let paths = Paths::from_env()?;
    let (_, current, settings) = apply::load(&paths)?;
    Ok((paths, Look::new(current, settings)))
}

fn open(paths: Paths, look: Look) -> iced::Result {
    macro_rules! fonts {
        ($($f:literal),*) => { vec![$(include_bytes!(concat!("../../../../../fonts/", $f)).as_slice().into()),*] };
    }
    mpris::start();
    let boot = move || {
        let mut app = App::new(paths.clone(), look.clone());
        let task = show(&mut app);
        (app, task)
    };
    let result = iced::daemon(boot, update, view)
        .title(|_: &App, _| "drg amp".to_owned())
        .subscription(watch)
        .style(|_, theme| iced::theme::Style { background_color: Color::TRANSPARENT, text_color: theme.palette().text })
        .settings(iced::Settings {
            id: Some(NAME.into()),
            fonts: fonts!("Nunito-600.ttf", "Nunito-700.ttf", "ChakraPetch-SemiBold.ttf", "ChakraPetch-Bold.ttf", "JetBrainsMono-500.ttf", "JetBrainsMono-700.ttf", "Bangers-Regular.ttf"),
            antialiasing: true,
            ..Default::default()
        })
        .run();
    spectrum::stop();
    result
}

fn watch(app: &App) -> Subscription<Message> {
    let mut all = vec![
        Subscription::run(engine::watch).map(Message::News),
        Subscription::run(|| feeds::from_socket("music")).map(Message::Told),
        window::close_events().map(Message::Closed),
    ];
    if app.window.is_some() {
        all.push(event::listen_with(|e, status, _| match e {
            // While something is being written, letters are letters.
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                let works = status == event::Status::Ignored || matches!(key, keyboard::Key::Named(Named::Escape | Named::ArrowUp | Named::ArrowDown));
                (works && !modifiers.logo() && !modifiers.alt()).then(|| Message::Key(key, modifiers.control()))
            }
            _ => None,
        }));
    }
    if app.listens() {
        all.push(Subscription::run(spectrum::watch).map(Message::Levels));
    }
    if app.sign_moves() || app.notice.is_some() {
        all.push(iced::time::every(Duration::from_millis(180)).map(|_| Message::Step));
    }
    Subscription::batch(all)
}

fn show(app: &mut App) -> Task<Message> {
    if app.window.is_some() {
        return Task::none();
    }
    let size = face::size(app);
    let (id, task) = window::open(window::Settings {
        size,
        // A window that does not change size floats, in Hyprland and in the rest.
        resizable: false,
        decorations: false,
        transparent: true,
        platform_specific: window::settings::PlatformSpecific { application_id: NAME.into(), ..Default::default() },
        ..Default::default()
    });
    app.window = Some(id);
    task.discard()
}

fn hide(app: &mut App) -> Task<Message> {
    (app.bars, app.peaks) = ([0.0; BARS], [0.0; BARS]);
    // Forgotten first: when the one that closes is the one there is, it was closed for good.
    app.window.take().map_or_else(Task::none, window::close)
}

/// In the workspace in view. If nobody knows, it is.
fn is_here() -> bool {
    #[derive(Deserialize)]
    struct Place {
        id: i64,
    }
    #[derive(Deserialize)]
    struct Window {
        class: String,
        workspace: Place,
    }
    fn ask<T: for<'a> Deserialize<'a>>(what: &str) -> Option<T> {
        let r = Command::new("hyprctl").args(["-j", what]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
        serde_json::from_slice(&r.stdout).ok()
    }
    let (Some(here), Some(all)) = (ask::<Place>("activeworkspace"), ask::<Vec<Window>>("clients")) else { return true };
    all.iter().find(|w| w.class == NAME).is_none_or(|w| w.workspace.id == here.id)
}

fn told(app: &mut App, what: &str) -> Task<Message> {
    match what {
        "toggle" | "show" if app.window.is_none() => return show(app),
        "toggle" => return Task::perform(feeds::job(is_here), |here| Message::Here(here.unwrap_or(true))),
        // It comes to where you are.
        "show" => return hide(app).chain(show(app)),
        "hide" => return hide(app),
        "quit" => return quit(),
        "reload" => match prepare() {
            Ok((_, look)) => {
                app.mono = look.mono();
                app.look = look;
            }
            Err(e) => eprintln!("{e}"),
        },
        _ => {}
    }
    Task::none()
}

fn quit() -> Task<Message> {
    spectrum::stop();
    send(&Order::Quit);
    iced::exit()
}

fn news(app: &mut App, n: News) -> Task<Message> {
    match n {
        News::Ready => {
            app.ready = true;
            send(&Order::Volume { to: app.kept.volume });
        }
        News::Signed { yes } => {
            app.signed = yes;
            (app.playlists, app.albums, app.found) = (None, None, None);
            if yes {
                return app.go(if app.queue.is_empty() { Tab::Playlists } else { app.tab });
            }
        }
        News::Protected { yes } => {
            app.broken = (!yes).then(|| [t("The songs are protected, and the part that opens them (Widevine)"), t("is missing. Tick Apple Music in Settings, Applications.")]);
        }
        News::State { playing, loading, paused, bitrate } => {
            (app.playing, app.loading, app.paused, app.bitrate) = (playing, loading, paused, bitrate);
            if !playing {
                (app.bars, app.peaks) = ([0.0; BARS], [0.0; BARS]);
            }
        }
        News::Track { track } => {
            if app.track.as_ref().map(|t| &t.id) != track.as_ref().map(|t| &t.id) {
                (app.step, app.at, app.seeking) = (0, 0, None);
            }
            app.track = track;
        }
        News::Time { at } => app.at = at,
        News::Queue { items, at } => {
            let at = usize::try_from(at).ok().filter(|n| *n < items.len());
            let moved = at != app.current;
            (app.queue, app.current) = (items, at);
            if app.tab == Tab::Queue {
                app.roll_to(app.scroll);
                if let Some(n) = at.filter(|_| moved) {
                    app.show_row(n);
                }
            }
        }
        News::Modes { shuffle, repeat, volume } => {
            (app.shuffle, app.repeat) = (shuffle, repeat);
            // Only if it was changed in Apple's page: what is being dragged wins.
            if app.ready && (volume - app.kept.volume).abs() > 0.011 {
                send(&Order::Volume { to: app.kept.volume });
            }
        }
        News::List { list, first, more, items } => {
            let to = match list {
                Shelf::Playlists => &mut app.playlists,
                Shelf::Albums => &mut app.albums,
                Shelf::Search => &mut app.found,
            };
            if first {
                *to = Some(items);
            } else {
                to.get_or_insert_default().extend(items);
            }
            if !more && app.waiting == Some(list) {
                app.waiting = None;
            }
            app.roll_to(app.scroll);
        }
        News::Failed { order, why } => {
            eprintln!("{order}: {why}");
            app.waiting = None;
            app.say(format!("{}: {why}", t("Apple Music says")));
        }
        News::Offline => app.say(t("There is no connection. It will keep trying.")),
        News::Missing => app.broken = Some([t("The part that plays is not installed."), t("Tick Apple Music in Settings, Applications.")]),
        News::Lost | News::Gone => {
            // The page starts over, and the queue was in it.
            (app.ready, app.playing, app.paused, app.track, app.at) = (false, false, false, None, 0);
            (app.queue, app.current) = (Vec::new(), None);
        }
        News::Other => {}
    }
    Task::none()
}

fn put_equalizer(app: &App) {
    static PUT: Latest<(Paths, Equalizer, Gains)> = Latest::new();
    let s = &app.look.settings;
    PUT.run((app.paths.clone(), s.equalizer, s.equalizer_bands), |(paths, which, bands)| {
        if let Err(e) = prefs::set_equalizer(&paths, which, &bands).and_then(|prefs| equalizer::put(&paths, &prefs)) {
            eprintln!("{e}");
        }
        // Its sound panel shows the same one.
        let _ = tell("shell", "reload");
    });
}

fn set_volume(app: &mut App, to: f32) {
    app.kept.volume = (to.clamp(0.0, 1.0) * 100.0).round() / 100.0;
    send(&Order::Volume { to: app.kept.volume });
    app.kept.save(&app.paths);
}

/// A piece opens or closes. Hyprland makes the window as big as the only size it admits; asking
/// for a size directly would leave the drawing stretched, because iced is not told.
fn resized(app: &App) -> Task<Message> {
    app.kept.save(&app.paths);
    let (Some(id), size) = (app.window, Some(face::size(app))) else { return Task::none() };
    let later = Task::future(feeds::job(|| thread::sleep(Duration::from_millis(250)))).then(move |_| window::size(id)).map(Message::Sized);
    window::set_max_size(id, None).chain(window::set_min_size(id, size)).chain(window::set_max_size(id, size)).chain(later)
}

fn press(app: &mut App, z: Zone) -> Task<Message> {
    if let Some(o) = face::order(z) {
        send(&o);
        return Task::none();
    }
    match z {
        Zone::Title => return app.window.map_or_else(Task::none, window::drag),
        Zone::Hide => return hide(app),
        Zone::Close => return quit(),
        Zone::Time => {
            app.kept.left = !app.kept.left;
            app.kept.save(&app.paths);
        }
        Zone::Equalizer => {
            app.kept.equalizer = !app.kept.equalizer;
            return resized(app);
        }
        Zone::List => {
            app.kept.list = !app.kept.list;
            return resized(app);
        }
        Zone::Find => {
            let same = std::mem::replace(&mut app.kept.list, true);
            let go = app.go(Tab::Search);
            return if same { go } else { resized(app).chain(go) };
        }
        Zone::Shuffle => send(&Order::Shuffle { on: !app.shuffle }),
        // None, all of them, the same one.
        Zone::Repeat => send(&Order::Repeat { mode: match app.repeat { 0 => 2, 2 => 1, _ => 0 } }),
        Zone::On | Zone::Preset => {
            let s = &mut app.look.settings;
            let mine = s.equalizer_bands.iter().any(|g| *g != 0.0);
            let n = Equalizer::ALL.iter().position(|e| *e == s.equalizer).unwrap_or(0);
            s.equalizer = match (z, s.equalizer) {
                (Zone::On, Equalizer::Flat) if mine => Equalizer::Custom,
                (Zone::On, Equalizer::Flat) => Equalizer::Natural,
                (Zone::On, _) => Equalizer::Flat,
                _ => Equalizer::ALL[(n + 1) % Equalizer::ALL.len()],
            };
            put_equalizer(app);
        }
        Zone::Tab(tab) => return app.go(tab),
        Zone::Row(n) => app.chosen = Some(n),
        _ => {}
    }
    Task::none()
}

fn drag(app: &mut App, z: Zone, f: f32) {
    match z {
        Zone::Seek if app.length() > 0.0 => app.seeking = Some(f),
        Zone::Volume => set_volume(app, f),
        Zone::Scroll => app.roll_to((f * app.shown().len().saturating_sub(face::fit(app)) as f32).round() as usize),
        Zone::Band(n) => {
            let gain = ((f64::from(f) * 2.0 - 1.0) * MOST * 2.0).round() / 2.0;
            let s = &mut app.look.settings;
            let mut gains = s.equalizer.gains(&s.equalizer_bands);
            if gains[n] != gain {
                // Touching any other one makes it yours, from where it was.
                gains[n] = gain;
                (s.equalizer, s.equalizer_bands) = (Equalizer::Custom, gains);
                put_equalizer(app);
            }
        }
        _ => {}
    }
}

fn start(app: &mut App, n: usize) -> Task<Message> {
    let Some(order) = face::open(app.shown(), n) else { return Task::none() };
    app.chosen = Some(n);
    send(&order);
    // What was found stays there, to try another one.
    if matches!(order, Order::Open { .. }) { app.go(Tab::Queue) } else { Task::none() }
}

/// The ones everybody had in their fingers: z, x, c, v, b.
fn key(app: &mut App, key: &keyboard::Key, control: bool) -> Task<Message> {
    let order = match key.as_ref() {
        keyboard::Key::Named(Named::Escape) => return hide(app),
        keyboard::Key::Named(k @ (Named::ArrowUp | Named::ArrowDown)) => {
            let last = app.shown().len().saturating_sub(1);
            let n = match (app.chosen, k) {
                (None, _) => app.scroll,
                (Some(n), Named::ArrowUp) => n.saturating_sub(1),
                (Some(n), _) => n + 1,
            };
            if app.kept.list && !app.shown().is_empty() {
                app.chosen = Some(n.min(last));
                app.show_row(n.min(last));
            }
            return Task::none();
        }
        keyboard::Key::Named(Named::Enter) => return app.chosen.map_or_else(Task::none, |n| start(app, n)),
        keyboard::Key::Named(k @ (Named::ArrowLeft | Named::ArrowRight)) if app.length() > 0.0 => {
            let to = app.at as f32 + if k == Named::ArrowLeft { -5.0 } else { 5.0 };
            Order::Seek { to: to.clamp(0.0, app.length()) }
        }
        keyboard::Key::Named(Named::Space) => Order::Toggle,
        keyboard::Key::Character("f") if control => return press(app, Zone::Find),
        keyboard::Key::Character(c) if !control => match c {
            "z" => Order::Previous,
            "x" => Order::Play,
            "c" => Order::Toggle,
            "v" => Order::Stop,
            "b" => Order::Next,
            "s" => return press(app, Zone::Shuffle),
            "r" => return press(app, Zone::Repeat),
            "+" => {
                set_volume(app, app.kept.volume + 0.05);
                return Task::none();
            }
            "-" => {
                set_volume(app, app.kept.volume - 0.05);
                return Task::none();
            }
            _ => return Task::none(),
        },
        _ => return Task::none(),
    };
    send(&order);
    Task::none()
}

fn update(app: &mut App, m: Message) -> Task<Message> {
    // These do not touch what is drawn once.
    if !matches!(m, Message::Levels(_) | Message::Step | Message::Nothing | Message::News(News::Time { .. })) {
        app.chrome.clear();
    }
    let task = match m {
        Message::News(n) => news(app, n),
        Message::Told(what) => told(app, &what),
        Message::Levels(new) => {
            for n in 0..BARS {
                app.bars[n] = new[n].max(app.bars[n] - 0.09);
                app.peaks[n] = app.bars[n].max(app.peaks[n] - 0.018);
            }
            return Task::none();
        }
        Message::Step => {
            app.step += 1;
            if app.notice.as_ref().is_some_and(|(_, when)| when.elapsed() > Duration::from_secs(8)) {
                app.notice = None;
                app.chrome.clear();
            }
            return Task::none();
        }
        Message::Press(z) => press(app, z),
        Message::Drag(z, f) => {
            drag(app, z, f);
            Task::none()
        }
        Message::Drop(Zone::Seek) => {
            if let Some(f) = app.seeking.take() {
                let to = f * app.length();
                app.at = to as u32;
                send(&Order::Seek { to });
            }
            Task::none()
        }
        Message::Start(n) => start(app, n),
        Message::Roll(y) => {
            // Touchpads give it in crumbs.
            app.rolled -= y * 3.0;
            let lines = app.rolled.trunc();
            app.rolled -= lines;
            app.roll_to(app.scroll.saturating_add_signed(lines as isize));
            Task::none()
        }
        Message::Louder(y) => {
            set_volume(app, app.kept.volume + y);
            Task::none()
        }
        Message::Typed(words) => {
            (app.words, app.chosen) = (words, None);
            Task::none()
        }
        Message::Submit => {
            // Enter opens what the arrows chose; with nothing chosen, it searches.
            if let Some(n) = app.chosen {
                start(app, n)
            } else {
                let term = app.words.trim().to_owned();
                if !term.is_empty() {
                    app.found = None;
                    app.ask(Shelf::Search, &Order::Search { term });
                }
                Task::none()
            }
        }
        Message::Key(k, control) => key(app, &k, control),
        Message::Drop(_) | Message::Nothing => Task::none(),
        // Closed from outside, as with Super + Q.
        Message::Closed(id) => if app.window == Some(id) { quit() } else { Task::none() },
        Message::Here(true) => hide(app),
        // Nobody listened: another one of the right size.
        Message::Sized(size) if app.window.is_some() && (size.height - face::height(app)).abs() > 1.5 => hide(app).chain(show(app)),
        Message::Sized(_) => Task::none(),
        Message::Here(false) => hide(app).chain(show(app)),
    };
    if !app.listens() {
        spectrum::stop();
    }
    mpris::put(mpris::Now { track: app.track.clone(), playing: app.playing, at: app.at, volume: app.kept.volume, shuffle: app.shuffle, repeat: app.repeat });
    task
}

fn view(app: &App, id: window::Id) -> Element<'_, Message> {
    let all = Stack::new().push(Canvas::new(Face(app)).width(Length::Fill).height(Length::Fill));
    let Some(r) = face::field(app).filter(|_| app.window == Some(id)) else { return all.into() };
    let [glass, lit, dim, accent] = face::field_colors(app);
    let font = Font { family: iced::font::Family::Name(app.mono), ..Font::DEFAULT };
    let input = text_input(t("Search Apple Music"), &app.words).id(FIELD).on_input(Message::Typed).on_submit(Message::Submit).size(14).font(font).padding([5, 10]);
    let corner = face::corner(app);
    let input = input.style(move |_, _| text_input::Style {
        background: Background::Color(glass),
        border: Border { radius: corner.into(), ..Border::default() },
        icon: lit,
        placeholder: dim,
        value: lit,
        selection: accent.scale_alpha(0.4),
    });
    all.push(container(container(input).center_y(r.height - 4.0).width(r.width - 4.0)).padding(Padding { top: r.y + 2.0, left: r.x + 2.0, ..Padding::ZERO })).into()
}

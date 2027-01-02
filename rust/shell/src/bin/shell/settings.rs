//! Everything that can be chosen, by sections.

mod devices;
mod firewall;
mod headset;
pub mod health;
mod lights;
mod mouse;
pub mod options;
mod printers;
mod shortcuts;
mod startup;
mod webapps;

use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use drg_core::{
    camera,
    i18n::{self, t, tf, tr},
    settings::{Animations, Entrance, GESTURE_JOBS, LOCK_AFTER, OnBoot, Place, SCREENSAVER, Screen, Travel, WALLPAPER_EVERY},
    system, wallpapers, weather,
};
use iced::{
    Alignment::Center,
    Color, Length, Padding, Subscription, Task,
    advanced::widget::{Id, Operation, operation::Outcome},
    widget::{Space, column, container, operation::{self, AbsoluteOffset}, row},
};
use jiff::{Timestamp, tz::TimeZone};
use shell::{
    arrange::{self, Act, Area, Item, Who},
    certificates::{self, Certificates, Problem},
    choices,
    feeds::job,
    apps::plain_text,
    icons::{self as ico, icon},
    look::{CONTROL, Shape, color},
    screens::{self, Light, Monitor},
    updates::{self, Updates},
};

use crate::{
    Message, Piece, Setting, Shell,
    panels::{entry, gap, list_called, on_off, rule, small_button},
};

/// What a new resolution waits for a yes before going back.
const TRIAL: Duration = Duration::from_secs(15);
/// More rows than these are of no use: better to type a little more.
const MOST: usize = 60;
/// Of the time zones, which have something below.
const ZONES: usize = 12;
/// The same in all the pages, or the panel would jump.
const HEIGHT: f32 = 660.0;
const LIST: &str = "settings";
pub const SEARCH: &str = "options";
/// How long the one that was looked for stays marked.
const MARKED: Duration = Duration::from_millis(2500);
/// The drawing of the monitors.
const PLAN: f32 = 250.0;

/// What there is on the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Look,
    Apps,
    Devices,
    Region,
    Safety,
    Screens,
    System,
}

impl Group {
    const ALL: [Self; 7] = [Self::Look, Self::Apps, Self::Devices, Self::Region, Self::Safety, Self::Screens, Self::System];

    pub fn name(self) -> &'static str {
        match self {
            Self::Look => t("Appearance"),
            Self::Apps => t("Apps and shortcuts"),
            Self::Devices => t("Devices"),
            Self::Region => t("Language and region"),
            Self::Safety => t("Privacy and security"),
            Self::Screens => t("Screens"),
            Self::System => t("System"),
        }
    }

    const fn drawing(self) -> &'static [u8] {
        match self {
            Self::Look => ico::THEME,
            Self::Apps => ico::APPS,
            Self::Devices => ico::MOUSE,
            Self::Region => ico::GLOBE,
            Self::Safety => ico::SHIELD,
            Self::Screens => ico::SCREEN,
            Self::System => ico::CHIP,
        }
    }

    /// The page that it opens with.
    const fn main(self) -> Section {
        match self {
            Self::Look => Section::Themes,
            Self::Apps => Section::Apps,
            Self::Devices => Section::Devices,
            Self::Region => Section::Region,
            Self::Safety => Section::Privacy,
            Self::Screens => Section::Screen,
            Self::System => Section::Updates,
        }
    }

    /// By name, in the language in use.
    fn all() -> Vec<Self> {
        let mut all = Self::ALL.to_vec();
        all.sort_by_cached_key(|g| plain_text(g.name()));
        all
    }

    fn pages(self, i: &Shell) -> Vec<Section> {
        let mut all: Vec<_> = Section::ALL.into_iter().filter(|s| s.group() == self && s.is_here(i)).collect();
        // The one that shows them all goes first.
        all.sort_by_cached_key(|s| (*s != Section::Devices, plain_text(s.name())));
        all
    }
}

/// A page of a group.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Themes,
    Motion,
    Startup,
    Screen,
    Night,
    Saver,
    Devices,
    Headset,
    Lights,
    Mouse,
    Keyboard,
    Touchpad,
    Printers,
    Apps,
    Shortcuts,
    Region,
    Privacy,
    Firewall,
    Certificate,
    Updates,
    Health,
    Backup,
    Game,
}

impl Section {
    const ALL: [Self; 23] = [Self::Themes, Self::Motion, Self::Startup, Self::Screen, Self::Night, Self::Saver, Self::Devices, Self::Headset, Self::Lights, Self::Mouse, Self::Keyboard, Self::Touchpad, Self::Printers, Self::Apps, Self::Shortcuts, Self::Region, Self::Privacy, Self::Firewall, Self::Certificate, Self::Updates, Self::Health, Self::Backup, Self::Game];

    /// For `drg panel`.
    pub fn of(name: &str) -> Option<Self> {
        Some(match name {
            "themes" => Self::Themes,
            "animations" => Self::Motion,
            "startup" => Self::Startup,
            "screen" | "monitors" => Self::Screen,
            "night" => Self::Night,
            "screensaver" => Self::Saver,
            "devices" => Self::Devices,
            "headset" => Self::Headset,
            "lights" => Self::Lights,
            "mouse" => Self::Mouse,
            "keyboard" => Self::Keyboard,
            "touchpad" => Self::Touchpad,
            "printers" => Self::Printers,
            "apps" => Self::Apps,
            "shortcuts" => Self::Shortcuts,
            "language" | "timezone" | "city" => Self::Region,
            "privacy" => Self::Privacy,
            "firewall" => Self::Firewall,
            "certificate" => Self::Certificate,
            "updates" => Self::Updates,
            "health" => Self::Health,
            "backup" => Self::Backup,
            "game" => Self::Game,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Themes => t("Theme"),
            Self::Motion => t("Windows and motion"),
            Self::Startup => t("Startup"),
            Self::Screen => t("Monitors"),
            Self::Night => t("Night light"),
            Self::Saver => t("Screensaver and lock"),
            Self::Devices => t("All"),
            Self::Headset => t("Headset"),
            Self::Lights => t("Lights"),
            Self::Mouse => t("Mouse"),
            Self::Keyboard => t("Keyboard"),
            Self::Touchpad => t("Touchpad"),
            Self::Printers => t("Printers"),
            Self::Apps => t("Applications"),
            Self::Shortcuts => t("Shortcuts"),
            Self::Region => t("Language and region"),
            Self::Privacy => t("Privacy"),
            Self::Firewall => t("Firewall"),
            Self::Certificate => t("Certificate"),
            Self::Updates => t("Updates"),
            Self::Health => t("Computer health"),
            Self::Backup => t("Backups"),
            Self::Game => t("Game mode"),
        }
    }

    pub const fn group(self) -> Group {
        match self {
            Self::Themes | Self::Motion | Self::Startup => Group::Look,
            Self::Screen | Self::Night | Self::Saver => Group::Screens,
            Self::Devices | Self::Headset | Self::Lights | Self::Mouse | Self::Keyboard | Self::Touchpad | Self::Printers => Group::Devices,
            Self::Apps | Self::Shortcuts => Group::Apps,
            Self::Region => Group::Region,
            Self::Privacy | Self::Firewall | Self::Certificate => Group::Safety,
            Self::Updates | Self::Health | Self::Backup | Self::Game => Group::System,
        }
    }

    /// Without a touchpad, a headset or lights there is nothing to choose about them.
    fn is_here(self, i: &Shell) -> bool {
        match self {
            Self::Touchpad => i.touchpad,
            Self::Headset => i.headset.is_some(),
            Self::Lights => i.lights.is_some(),
            _ => true,
        }
    }
}

/// What takes a moment to find out, looked up each time the panel opens.
#[derive(Debug, Clone, Default)]
pub struct Loaded {
    monitors: Vec<Monitor>,
    light: Option<f32>,
    keys_light: Option<f32>,
    layouts: Vec<(String, String)>,
    zones: Vec<String>,
    zone: Option<String>,
    mac: bool,
    /// There is a webcam, but not its driver.
    camera_waits: bool,
}

/// How a monitor is going to be, before it is.
#[derive(Debug, Clone, PartialEq)]
struct Draft {
    size: (u32, u32),
    rate: f32,
    scale: f64,
    /// Its corner among the others.
    at: (i32, i32),
    /// It shows the same as the first one.
    copies: bool,
    transform: u8,
}

impl Draft {
    fn of(m: &Monitor) -> Self {
        Self { size: (m.width, m.height), rate: m.rate, scale: m.scale, at: (m.x, m.y), copies: m.is_mirror(), transform: m.transform }
    }

    /// The room it takes.
    fn area(&self) -> Area {
        let over = |n: u32| (f64::from(n) / self.scale.max(0.1)).round() as i32;
        let (w, h) = (over(self.size.0), over(self.size.1));
        let (w, h) = if self.transform % 2 == 1 { (h, w) } else { (w, h) };
        Area { x: self.at.0, y: self.at.1, w, h }
    }

    fn differs(&self, other: &Self) -> bool {
        self.size != other.size || (self.rate - other.rate).abs() > 0.05 || (self.scale - other.scale).abs() > 0.005 || (self.at != other.at && !self.copies) || self.copies != other.copies || self.transform != other.transform
    }

    fn step(mut self, m: &Monitor, what: Part, by: i32) -> Self {
        match what {
            Part::Size => {
                let all = m.sizes();
                self.size = all[next(all.iter().position(|s| *s == self.size), all.len(), by)];
                self.rate = m.rates(self.size)[0];
                // The closest one that this size admits.
                let far = |s: &f64| (s - self.scale).abs();
                self.scale = screens::scales(self.size).into_iter().min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(1.0);
            }
            Part::Rate => {
                let all = m.rates(self.size);
                self.rate = all[next(all.iter().position(|r| (r - self.rate).abs() < 0.05), all.len(), by)];
            }
            Part::Scale => {
                let all = screens::scales(self.size);
                if !all.is_empty() {
                    self.scale = all[next(all.iter().position(|s| (s - self.scale).abs() < 0.005), all.len(), by)];
                }
            }
        }
        self
    }
}

/// The one beside it, without going past the ends.
fn next(at: Option<usize>, len: usize, by: i32) -> usize {
    at.map_or(0, |n| n.saturating_add_signed(by as isize).min(len - 1))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Size,
    Rate,
    Scale,
}

/// What is going to be saved for a monitor. `None`: nothing, as the computer decides.
#[derive(Debug, Clone)]
pub struct ScreenChange {
    /// By what it is, and its connector: an older version saved it by that one.
    pub key: String,
    pub name: String,
    pub screen: Option<Screen>,
}

struct Trial {
    before: Vec<ScreenChange>,
    until: Instant,
}

#[derive(Default)]
pub struct State {
    pub section: Section,
    now: Loaded,
    drafts: HashMap<String, Draft>,
    /// The monitor whose details are in view, by its connector.
    chosen: Option<String>,
    trial: Option<Trial>,
    typed: String,
    /// What is being looked for, and which of the results is chosen.
    q: String,
    nth: usize,
    /// The one that was looked for, marked until then.
    pub aim: Option<(Opt, Instant)>,
    /// The time zone or the city, while another is chosen.
    picking: Option<Opt>,
    cities: Option<Vec<(Place, String)>>,
    /// `None`: still looking.
    certificates: Option<Certificates>,
    /// The file that is open, waiting for its password.
    file: Option<PathBuf>,
    password: String,
    /// The one that has just been loaded.
    done: Option<PathBuf>,
    printers: printers::State,
    headset: headset::State,
    lights: lights::State,
    pub mouse: mouse::State,
    /// The printers that were added, by name.
    queues: Vec<String>,
    pub keys: shortcuts::State,
    firewall: firewall::State,
    health: health::State,
    webapps: webapps::State,
    startup: startup::State,
    /// The swipe that is open.
    swipe: Option<&'static str>,
    busy: bool,
    failed: Option<String>,
}

impl State {
    pub fn is_trying(&self) -> bool {
        self.trial.is_some()
    }

    pub fn is_looking(&self) -> bool {
        !self.q.is_empty()
    }

    pub fn closed(&mut self) {
        (self.typed, self.cities, self.failed) = (String::new(), None, None);
        (self.q, self.nth, self.aim, self.picking) = (String::new(), 0, None, None);
        (self.password, self.file, self.done) = (String::new(), None, None);
        self.printers.closed();
        self.headset.closed();
        self.lights.closed();
        self.mouse.closed();
        self.keys.closed();
        self.firewall.closed();
        self.health.closed();
        self.webapps.closed();
        self.startup.closed();
        self.drafts.clear();
        self.swipe = None;
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    Loaded(Box<Loaded>),
    Monitors(Vec<Monitor>),
    Go(Section),
    Typed(String),
    /// In the search of all the options.
    Look(String),
    /// Something typed anywhere else, which is for the search.
    Also(String),
    Choose(i32),
    /// Goes to the chosen result.
    Enter,
    Jump(Opt),
    /// The mark of the one that was looked for goes away.
    Unmark,
    Pick(Opt),
    Light(Light, f32),
    Step(String, Part, i32),
    /// In the drawing of the monitors.
    Plan(Act),
    /// Whether it shows the same as the first one.
    Copy(String, bool),
    Try,
    /// One that is not here, by its key in the settings.
    Forget(String),
    /// Whether the workspaces leave that monitor alone.
    Fix(String, bool),
    /// Leaves the monitors as the computer would by itself.
    Automatic,
    Keep,
    Back,
    Tick,
    Zone(String),
    ZoneSet(String, Option<String>),
    Search,
    Cities(Result<Vec<(Place, String)>, String>),
    Locate,
    Located(Result<Place, String>),
    Place(Option<Place>),
    Check,
    Checked(Option<String>),
    /// WhatsApp and Telegram ask again about the camera and the microphone.
    AskAgain,
    LookForCertificates,
    Certificates(Certificates),
    /// Opens a file, or closes it.
    File(PathBuf),
    Password(String),
    Printers(printers::Event),
    Headset(headset::Event),
    Lights(lights::Event),
    Mouse(mouse::Event),
    Queues(Vec<String>),
    Shortcuts(shortcuts::Event),
    Firewall(firewall::Event),
    Health(health::Event),
    WebApps(webapps::Event),
    Startup(startup::Event),
    /// Opens the jobs of a swipe, or closes them.
    Swipe(&'static str),
    Load,
    Loading(PathBuf, Option<String>),
}

/// The printers, for as long as their section is in view.
pub fn watch_printers() -> Subscription<Message> {
    Subscription::run(shell::printers::watch).map(|p| send(Event::Printers(printers::Event::Now(p))))
}

pub use shortcuts::listen;
use options::Opt;

fn send(e: Event) -> Message {
    Message::Set(e)
}

pub fn load(i: &Shell) -> Task<Message> {
    let look = || {
        Box::new(Loaded {
            monitors: screens::monitors(),
            light: screens::light(Light::Screen),
            keys_light: screens::light(Light::Keyboard),
            layouts: choices::layouts(),
            zones: choices::zones(),
            zone: choices::zone(),
            mac: system::is_mac(),
            camera_waits: camera::waits_for_driver(),
        })
    };
    // The search needs to know the options that the mouse and the headset have.
    Task::batch([Task::perform(job(look), |l| l.map_or(Message::Nothing, |l| send(Event::Loaded(l)))), mouse::look(i), headset::look(i)])
}

/// Once Hyprland has had time to change it.
/// What went wrong, for whoever is looking; the detail, which is in English, for the log.
fn told<T>(r: drg_core::Res<T>, what: &str) -> Result<T, String> {
    r.map_err(|e| {
        eprintln!("{e}");
        what.to_owned()
    })
}

fn look_again() -> Task<Message> {
    let look = || {
        thread::sleep(Duration::from_millis(1500));
        screens::monitors()
    };
    Task::perform(job(look), |m| m.map_or(Message::Nothing, |m| send(Event::Monitors(m))))
}

fn save(s: Setting) -> Task<Message> {
    Task::done(Message::Save(s))
}

/// What is saved for a monitor: by what it is or, from before that, by its connector.
fn saved<'a>(i: &'a Shell, m: &Monitor) -> Option<&'a Screen> {
    let all = &i.e.settings.screens;
    all.get(&m.key(&i.set.now.monitors)).or_else(|| all.get(&m.name))
}

fn is_fixed(i: &Shell, m: &Monitor) -> bool {
    let key = m.key(&i.set.now.monitors);
    i.e.settings.fixed_screens.iter().any(|k| *k == key || *k == m.name)
}

fn write_screens(all: Vec<ScreenChange>) -> Task<Message> {
    Task::batch([save(Setting::Screens(all)), look_again()])
}

/// Saves what `new` says of each monitor, for now.
fn begin_trial(i: &mut Shell, new: impl Fn(&Monitor) -> Option<Screen>) -> Task<Message> {
    let all = &i.set.now.monitors;
    let change = |m: &Monitor, screen: Option<Screen>| ScreenChange { key: m.key(all), name: m.name.clone(), screen };
    let mut before: Vec<ScreenChange> = all.iter().map(|m| change(m, saved(i, m).cloned())).collect();
    let after = all.iter().map(|m| change(m, new(m))).collect();
    // A second change before saying yes goes back to the one that was good.
    if let Some(old) = i.set.trial.take() {
        before.retain(|b| !old.before.iter().any(|o| o.key == b.key));
        before.extend(old.before);
    }
    i.set.trial = Some(Trial { before, until: Instant::now() + TRIAL });
    write_screens(after)
}

/// Changes one of them, and the others make way for it, or it finds a place among them.
fn rearrange(i: &mut Shell, name: &str, dragged: bool, change: impl FnOnce(&Monitor, Draft) -> Draft) {
    let Some(m) = i.set.now.monitors.iter().find(|m| m.name == name) else { return };
    let before = draft(i, m);
    let new = change(m, before.clone());
    // Its details, or how often it is drawn, leave the rest alone.
    let same_room = new.area() == before.area() && new.copies == before.copies;
    i.set.drafts.insert(name.to_owned(), new);
    if same_room {
        return;
    }
    let (names, mut areas) = in_place(i);
    if let Some(n) = names.iter().position(|n| n == name) {
        areas = arrange::settle(&areas, if dragged { Who::Moves(n) } else { Who::Stays(n) });
    } else if !areas.is_empty() {
        // It has just left its place.
        areas = arrange::settle(&areas, Who::Stays(0));
    }
    arrange::from_zero(&mut areas);
    for (name, a) in names.into_iter().zip(areas) {
        if let Some(m) = i.set.now.monitors.iter().find(|m| m.name == name) {
            let d = Draft { at: (a.x, a.y), ..draft(i, m) };
            i.set.drafts.insert(name, d);
        }
    }
}

/// The ones that have a place of their own, and which.
fn in_place(i: &Shell) -> (Vec<String>, Vec<Area>) {
    i.set.now.monitors.iter().map(|m| (m, draft(i, m))).filter(|(_, d)| !d.copies).map(|(m, d)| (m.name.clone(), d.area())).unzip()
}

fn is_changed(i: &Shell) -> bool {
    i.set.now.monitors.iter().any(|m| draft(i, m).differs(&Draft::of(m)))
}

pub fn update(i: &mut Shell, event: Event) -> Task<Message> {
    let s = &mut i.set;
    match event {
        Event::Loaded(l) => s.now = *l,
        Event::Monitors(m) => {
            s.now.monitors = m;
            s.drafts.clear();
        }
        Event::Go(section) => {
            s.closed();
            s.section = section;
            let top = operation::scroll_to(LIST, AbsoluteOffset { x: 0.0, y: 0.0 });
            return top.chain(match section {
                Section::Themes => crate::thumbnails(i),
                // One may have just been added, as a web page for example.
                Section::Shortcuts => crate::look_for_apps(i.app_photos.clone()),
                // Its pictures, too.
                Section::Startup => Task::batch([crate::thumbnails(i), look_for(i, section)]),
                _ => look_for(i, section),
            });
        }
        Event::Typed(q) => s.typed = q.chars().take(80).collect(),
        Event::Look(q) => (s.q, s.nth) = (q.chars().take(80).collect(), 0),
        // While the keys of a shortcut are awaited, they are for it.
        Event::Also(_) if s.keys.is_listening() => {}
        Event::Also(q) => {
            s.q.push_str(&q);
            s.nth = 0;
            return Task::batch([operation::focus(SEARCH), operation::move_cursor_to_end(SEARCH)]);
        }
        Event::Choose(by) => i.set.nth = next(Some(i.set.nth), options::find(i, &i.set.q).len().max(1), by),
        Event::Enter => {
            if let Some(o) = options::find(i, &i.set.q).get(i.set.nth) {
                return update(i, Event::Jump(*o));
            }
        }
        Event::Jump(o) => {
            let there = if s.section == o.section() {
                (s.q, s.nth) = (String::new(), 0);
                Task::none()
            } else {
                update(i, Event::Go(o.section()))
            };
            return there.chain(aim(i, o));
        }
        Event::Unmark => s.aim = s.aim.take_if(|(_, until)| *until > Instant::now()),
        Event::Pick(o) => {
            (s.typed, s.cities, s.failed) = (String::new(), None, None);
            s.picking = (s.picking != Some(o)).then_some(o);
            return if s.picking.is_some() { operation::focus("choice") } else { Task::none() };
        }
        Event::Light(which, v) => {
            let v = if which == Light::Screen { v.max(0.01) } else { v };
            match which {
                Light::Screen => s.now.light = Some(v),
                Light::Keyboard => s.now.keys_light = Some(v),
            }
            screens::set_light(which, v);
        }
        Event::Step(name, what, by) => rearrange(i, &name, false, |m, d| d.step(m, what, by)),
        Event::Plan(Act::Choose(name)) => s.chosen = Some(name),
        Event::Plan(Act::Turn(name)) => {
            // Flipped, it goes on being flipped.
            rearrange(i, &name, false, |_, d| Draft { transform: (d.transform & 4) | ((d.transform + 1) & 3), ..d });
            i.set.chosen = Some(name);
        }
        Event::Plan(Act::Drop(name, x, y)) => rearrange(i, &name, true, |_, d| Draft { at: (x, y), ..d }),
        Event::Copy(name, on) => rearrange(i, &name, true, |_, d| Draft { copies: on, ..d }),
        Event::Try => {
            let first = s.now.monitors.first().map(|m| m.name.clone()).unwrap_or_default();
            let alone = s.now.monitors.len() < 2;
            let drafts: HashMap<String, Draft> = i.set.now.monitors.iter().map(|m| (m.name.clone(), draft(i, m))).collect();
            return begin_trial(i, |m| {
                let d = drafts.get(&m.name)?;
                let position = if d.copies { Some(format!("mirror:{first}")) } else { (!alone).then(|| format!("{}x{}", d.at.0, d.at.1)) };
                Some(Screen { mode: format!("{}x{}@{:.2}", d.size.0, d.size.1, d.rate), scale: d.scale, position, transform: d.transform })
            });
        }
        Event::Forget(key) => {
            let fixed = &i.e.settings.fixed_screens;
            let rest: Vec<String> = fixed.iter().filter(|k| **k != key).cloned().collect();
            let unfix = if rest.len() < fixed.len() { save(Setting::Fixed(rest)) } else { Task::none() };
            return Task::batch([unfix, save(Setting::Screens(vec![ScreenChange { name: key.clone(), key, screen: None }]))]);
        }
        Event::Fix(name, on) => return save(Setting::Fixed(screens::fix(&s.now.monitors, &i.e.settings.fixed_screens, &name, on))),
        Event::Automatic => return begin_trial(i, |_| None),
        Event::Keep => s.trial = None,
        Event::Tick if s.trial.as_ref().is_none_or(|t| t.until > Instant::now()) => {}
        Event::Back | Event::Tick => {
            if let Some(t) = s.trial.take() {
                return write_screens(t.before);
            }
        }
        Event::Zone(name) => {
            (s.busy, s.failed) = (true, None);
            return Task::perform(job(move || (told(choices::set_zone(&name), t("The time zone could not be changed.")).err(), name)), |r| r.map_or(Message::Nothing, |(e, name)| send(Event::ZoneSet(name, e))));
        }
        Event::ZoneSet(name, error) => {
            s.busy = false;
            if error.is_none() {
                // The clock would take minutes to notice by itself.
                i.zone = TimeZone::get(&name).ok();
                (s.now.zone, s.typed, s.picking) = (Some(name), String::new(), None);
            }
            s.failed = error;
            i.now = i.time();
        }
        Event::Search => {
            if !s.typed.trim().is_empty() && !s.busy {
                (s.busy, s.failed) = (true, None);
                let name = s.typed.clone();
                return Task::perform(job(move || told(weather::find(&name), t("The city could not be looked up. Check the internet connection."))), |r| r.map_or(Message::Nothing, |r| send(Event::Cities(r))));
            }
        }
        Event::Cities(r) => {
            s.busy = false;
            match r {
                Ok(c) => s.cities = Some(c),
                Err(e) => s.failed = Some(e),
            }
        }
        Event::Locate => {
            (s.busy, s.failed) = (true, None);
            return Task::perform(job(|| told(weather::locate(), t("Your city could not be found out. Search for it by its name."))), |r| r.map_or(Message::Nothing, |r| send(Event::Located(r))));
        }
        Event::Located(r) => {
            s.busy = false;
            match r {
                Ok(p) => return Task::done(send(Event::Place(Some(p)))),
                Err(e) => s.failed = Some(e),
            }
        }
        Event::Place(p) => {
            (s.typed, s.cities, s.picking) = (String::new(), None, None);
            i.weather = None;
            return save(Setting::Place(p));
        }
        Event::Check => {
            (s.busy, s.failed) = (true, None);
            return Task::perform(job(|| told(updates::check(), t("Could not check for updates.")).err()), |r| send(Event::Checked(r.flatten())));
        }
        Event::Checked(error) => (s.busy, s.failed) = (false, error),
        Event::AskAgain => {
            for file in answers(&i.paths) {
                if let Err(e) = std::fs::remove_file(&file) {
                    eprintln!("{}: {e}", file.display());
                }
            }
        }
        Event::LookForCertificates => {
            s.certificates = None;
            return look_for_certificates();
        }
        Event::Certificates(c) => s.certificates = Some(c),
        Event::File(file) => {
            let same = s.file.as_ref() == Some(&file);
            (s.password, s.failed, s.done) = (String::new(), None, None);
            s.file = (!same).then_some(file);
            return operation::focus("password");
        }
        Event::Shortcuts(e) => return shortcuts::update(i, e),
        Event::Headset(e) => return headset::update(i, e),
        Event::Lights(e) => return lights::update(i, e),
        Event::Mouse(e) => return mouse::update(i, e),
        Event::Queues(all) => s.queues = all,
        Event::Printers(e) => return printers::update(&mut s.printers, e),
        Event::Firewall(e) => return firewall::update(&mut s.firewall, i.open.is_some(), e),
        Event::Health(e) => return health::update(&mut s.health, e),
        Event::WebApps(e) => return webapps::update(&mut s.webapps, &i.paths, e),
        Event::Startup(e) => return startup::update(&mut s.startup, &i.paths, e),
        Event::Swipe(name) => s.swipe = (s.swipe != Some(name)).then_some(name),
        Event::Password(p) => s.password = p.chars().take(256).collect(),
        Event::Load => {
            if s.busy {
                return Task::none();
            }
            let Some(file) = s.file.clone() else { return Task::none() };
            (s.busy, s.failed) = (true, None);
            let password = std::mem::take(&mut s.password);
            return Task::perform(job(move || (certificates::load(&file, &password).err().map(why), file)), |r| r.map_or(Message::Nothing, |(e, file)| send(Event::Loading(file, e))));
        }
        Event::Loading(file, error) => {
            s.busy = false;
            // The panel may be closed by now, or showing something else.
            if s.file.as_ref() == Some(&file) {
                if error.is_some() {
                    s.failed = error;
                    // To type it again.
                    return operation::focus("password");
                }
                (s.file, s.done) = (None, Some(file));
            }
            return look_for_certificates();
        }
    }
    Task::none()
}

/// What a section needs to find out when it comes into view.
pub fn look_for(i: &Shell, section: Section) -> Task<Message> {
    match section {
        Section::Certificate => look_for_certificates(),
        Section::Startup => startup::look(&i.paths),
        Section::Firewall => firewall::look(),
        Section::Devices => devices::look(i),
        Section::Headset => headset::look(i),
        Section::Mouse => mouse::look(i),
        Section::Apps => webapps::look(),
        Section::Health => health::look(),
        _ => Task::none(),
    }
}

fn look_for_certificates() -> Task<Message> {
    Task::perform(job(certificates::look), |c| c.map_or(Message::Nothing, |c| send(Event::Certificates(c))))
}

fn why(p: Problem) -> String {
    match p {
        Problem::NoProfile => t("Open Firefox once, so that it has where to keep it, and try again."),
        Problem::WrongPassword => t("That is not its password."),
        Problem::Protected => t("Firefox has a primary password, so only Firefox can load it: Settings, Privacy & Security, Certificates."),
        Problem::NotACertificate => t("That file has no certificate inside."),
        Problem::Other => t("The certificate could not be loaded."),
    }
    .to_owned()
}

/// Marks an option, and brings it into view once its page is there.
pub fn aim(i: &mut Shell, o: Opt) -> Task<Message> {
    i.set.aim = Some((o, Instant::now() + MARKED));
    let later = Task::perform(job(|| thread::sleep(MARKED + Duration::from_millis(50))), |_| send(Event::Unmark));
    Task::batch([iced::advanced::widget::operate(Find { id: o.id().into(), list: None, at: None }).discard(), later])
}

/// Looks where a thing is and scrolls the list until it is in the middle.
struct Find {
    id: Id,
    /// What is seen of the list, and all of it.
    list: Option<(iced::Rectangle, iced::Rectangle)>,
    at: Option<iced::Rectangle>,
}

impl Operation<()> for Find {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<()>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: iced::Rectangle) {
        if id == Some(&self.id) {
            self.at = Some(bounds);
        }
    }

    fn scrollable(&mut self, id: Option<&Id>, bounds: iced::Rectangle, content: iced::Rectangle, _: iced::Vector, _: &mut dyn iced::advanced::widget::operation::Scrollable) {
        if id == Some(&Id::new(LIST)) {
            self.list = Some((bounds, content));
        }
    }

    fn finish(&self) -> Outcome<()> {
        let (Some((seen, all)), Some(at)) = (self.list, self.at) else { return Outcome::None };
        let y = (at.y - all.y - ((seen.height - at.height) / 2.0).max(0.0)).clamp(0.0, (all.height - seen.height).max(0.0));
        Outcome::Chain(Box::new(iced::advanced::widget::operation::scrollable::scroll_to(Id::new(LIST), AbsoluteOffset { x: None, y: Some(y) })))
    }
}

/// Whatever is typed that no field has taken: it goes to the search.
pub fn watch_typing() -> Subscription<Message> {
    iced::event::listen_with(|e, status, _| match e {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { text: Some(text), modifiers, .. }) if status == iced::event::Status::Ignored && !modifiers.control() && !modifiers.alt() && !modifiers.logo() && text.chars().all(char::is_alphanumeric) => Some(send(Event::Also(text.to_string()))),
        _ => None,
    })
}

pub fn view(i: &Shell) -> Piece<'_> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let waiting = |here: bool| Some(i.updates.pending.len()).filter(|n| here && *n > 0);
    let looking = !i.set.q.trim().is_empty();
    let hint = icon(ico::MAGNIFIER, 17.0, color(c.muted));
    let look = entry(i, SEARCH, t("Search"), &i.set.q, false, |q| send(Event::Look(q)), send(Event::Enter));
    let look = iced::widget::stack![look, container(hint).align_right(Length::Fill).center_y(42).padding([0, 12])];
    let mut groups = column![container(column![e.sign(t("Settings"), 21.0, c.text, true), e.label(drg_core::NAME, 14.0, c.muted, false)].spacing(2)).padding(Padding { left: 4.0, ..Padding::ZERO }), look, Space::new().height(4)].spacing(4).width(224);
    let group = i.set.section.group();
    for g in Group::all() {
        let on = g == group && !looking;
        let col = if on { c.accent } else { c.text };
        let n = waiting(g == Group::System);
        let cells = row![icon(g.drawing(), 19.0, color(col)), e.label(g.name(), 16.0, col, true)].push(n.map(|_| gap())).push(n.map(|n| e.badge(n))).spacing(12).align_y(Center).padding([0, 12]).height(42).width(Length::Fill);
        groups = groups.push(e.piece(CONTROL).fill(if on { color(c.raised) } else { Color::TRANSPARENT }).hover(color(c.raised)).on_press(send(Event::Go(g.main()))).around(cells));
    }
    let head: Piece<'_> = if looking {
        title(i, t("Results"))
    } else {
        let pages = group.pages(i);
        let tabs = (pages.len() > 1).then(|| {
            row(pages.into_iter().map(|s| {
                let on = s == i.set.section;
                let cells = row![e.label(s.name(), 16.0, if on { c.accent } else { c.muted }, true)].push(waiting(s == Section::Updates).map(|n| e.badge(n))).spacing(8).align_y(Center).padding([0, 12]).height(36);
                e.piece(CONTROL).fill(if on { color(c.raised) } else { Color::TRANSPARENT }).hover(color(c.raised)).on_press(send(Event::Go(s))).around(cells)
            }))
            .spacing(4)
            .wrap()
        });
        column![title(i, group.name()), tabs].spacing(12).into()
    };
    let mut inner = column![].spacing(18);
    inner = inner.push(if looking { results(i) } else { page(i) });
    // That of a certificate goes beside its file.
    inner = inner.push(i.set.failed.as_ref().filter(|_| !looking && i.set.section != Section::Certificate).map(|f| note(i, f.clone(), true)));
    let inner = inner.padding(Padding { right: 14.0, ..Padding::ZERO });
    // Wherever one goes meanwhile, the question stays in view. Something is always there, or
    // the list would forget how far down it was.
    let question = match &i.set.trial {
        Some(t) => container(trial(i, t)).padding(Padding { bottom: 14.0, ..Padding::ZERO }),
        None => container(Space::new()),
    };
    row![groups, column![question, container(head).padding(Padding { bottom: 14.0, ..Padding::ZERO }), list_called(i, LIST, inner, HEIGHT)].width(Length::Fill).height(HEIGHT)].spacing(26).padding(24).into()
}

fn page(i: &Shell) -> Piece<'_> {
    match i.set.section {
        Section::Themes => themes(i),
        Section::Motion => motion(i),
        Section::Startup => startup::view(i),
        Section::Screen => screen(i),
        Section::Night => night_light(i),
        Section::Saver => saver(i),
        Section::Devices => devices::view(i),
        Section::Headset => headset::view(i),
        Section::Lights => lights::view(i),
        Section::Mouse => mouse::view(i),
        Section::Keyboard => keyboard(i),
        Section::Touchpad => touchpad(i),
        Section::Printers => whole(i, Opt::Printers, printers::view(i)),
        Section::Apps => column![
            card(i, vec![in_terminal(i, Opt::Install, t("Opens a terminal to choose which ones to install"), t("Choose"), crate::APPS)]),
            card(i, vec![at(i, Opt::WebApps, webapps::view(i))]),
        ]
        .spacing(16)
        .into(),
        Section::Shortcuts => whole(i, Opt::Shortcuts, shortcuts::view(i)),
        Section::Region => region(i),
        Section::Privacy => privacy(i),
        Section::Firewall => firewall::view(i),
        Section::Certificate => whole(i, Opt::Certificate, certificate(i)),
        Section::Updates => pending(i),
        Section::Health => health::view(i),
        Section::Backup => backup(i),
        Section::Game => column![card(i, vec![switch(i, Opt::Game)]), note(i, t("Without animations, blur or notices, so that everything is for the game. From Steam, it turns on by itself with drg play %command% in the launch options."), false)].spacing(12).into(),
    }
}

fn results(i: &Shell) -> Piece<'_> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let hits = options::find(i, &i.set.q);
    if hits.is_empty() {
        return note(i, t("Nothing by that name. Try another word, in English or in your language."), false);
    }
    let rows = hits.into_iter().enumerate().map(|(n, o)| {
        let (page, group) = (o.section().name(), o.section().group());
        let place = if page == group.name() { page.to_owned() } else { format!("{} › {page}", group.name()) };
        let words = column![e.label(o.name(), 16.0, c.text, true), e.label(place, 14.0, c.muted, false)].spacing(1);
        let now: Option<Piece<'_>> = match o.switch(i) {
            Some((on, m)) => Some(on_off(i, on, m)),
            None => o.now(i).map(|v| container(e.label(v, 15.0, c.accent, true)).max_width(190).clip(true).into()),
        };
        let cells = row![icon(group.drawing(), 20.0, color(c.accent)), container(words).width(Length::Fill).clip(true)].push(now).spacing(14).align_y(Center).padding([0, 14]).height(56);
        e.piece(CONTROL).fill(if n == i.set.nth { color(c.raised) } else { Color::TRANSPARENT }).hover(color(c.raised)).on_press(options::jump(o)).around(cells)
    });
    column(rows).spacing(2).into()
}

/// An option in its page: where the search takes to, and marked if it did.
fn at<'a>(i: &Shell, o: Opt, what: impl Into<Piece<'a>>) -> Piece<'a> {
    marked(i, o, inset(what))
}

/// The same, for one that fills its page or has a card for itself.
fn whole<'a>(i: &Shell, o: Opt, what: impl Into<Piece<'a>>) -> Piece<'a> {
    marked(i, o, what.into())
}

fn marked<'a>(i: &Shell, o: Opt, what: Piece<'a>) -> Piece<'a> {
    let piece = i.e.piece(CONTROL);
    let is_it = i.set.aim.is_some_and(|(x, _)| x == o);
    container(if is_it { piece.border(vec![color(i.e.theme.colors.accent)], 2.0) } else { piece }.around(what)).id(o.id()).into()
}

/// With the room that its mark needs.
fn inset<'a>(what: impl Into<Piece<'a>>) -> Piece<'a> {
    container(what).padding([7, 10]).width(Length::Fill).into()
}

/// Options that go together, one under the other.
fn card<'a>(i: &Shell, rows: Vec<Piece<'a>>) -> Piece<'a> {
    let mut all = column![].spacing(6);
    for (n, r) in rows.into_iter().enumerate() {
        all = all.push((n > 0).then(|| container(rule(i)).padding([0, 10]))).push(r);
    }
    i.e.piece(CONTROL).fill(color(i.e.theme.colors.raised).scale_alpha(0.4)).around(container(all).padding(8).width(Length::Fill))
}

fn note<'a>(i: &Shell, text: impl Into<String>, alert: bool) -> Piece<'a> {
    let c = &i.e.theme.colors;
    i.e.label(text.into(), 15.0, if alert { c.alert } else { c.muted }, false).wrapping(iced::widget::text::Wrapping::WordOrGlyph).width(Length::Fill).into()
}

fn title<'a>(i: &Shell, name: &'static str) -> Piece<'a> {
    i.e.sign(name, 21.0, i.e.theme.colors.text, true).into()
}

/// A name on the left and what is chosen on the right.
fn line<'a>(i: &Shell, name: &'static str, what: impl Into<Piece<'a>>) -> Piece<'a> {
    row![i.e.label(name, 16.0, i.e.theme.colors.text, false), gap(), what.into()].align_y(Center).into()
}

/// One of those that `Opt::switch` knows.
fn switch<'a>(i: &Shell, o: Opt) -> Piece<'a> {
    let (on, m) = o.switch(i).unwrap_or((false, Message::Nothing));
    at(i, o, line(i, o.name(), on_off(i, on, m)))
}

/// The same, with what it does under its name.
fn told_switch<'a>(i: &Shell, o: Opt, about: &'static str) -> Piece<'a> {
    let (on, m) = o.switch(i).unwrap_or((false, Message::Nothing));
    at(i, o, row![words(i, o.name(), about), on_off(i, on, m)].spacing(12).align_y(Center))
}

fn words<'a>(i: &Shell, name: &'static str, about: impl Into<String>) -> Piece<'a> {
    column![i.e.label(name, 16.0, i.e.theme.colors.text, false), note(i, about, false)].spacing(2).width(Length::Fill).into()
}

/// The name above and the options below, in as many rows as they need.
fn choices<'a>(i: &Shell, o: Opt, all: Vec<(String, bool, Message)>) -> Piece<'a> {
    at(i, o, buttons(i, o.name(), all))
}

fn buttons<'a>(i: &Shell, name: &'static str, all: Vec<(String, bool, Message)>) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let buttons = all.into_iter().map(|(name, on, m)| e.button(container(e.label(name, 16.0, if on { c.ink } else { c.text }, true)).padding([0, 15]).center_y(42), on, m));
    column![e.label(name, 16.0, c.text, false), row(buttons).spacing(8).wrap()].spacing(8).into()
}

fn slider<'a>(i: &Shell, o: Opt, text: String, fraction: f32, on_move: impl Fn(f32) -> Message + 'a) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    at(i, o, column![row![e.label(o.name(), 16.0, c.text, false), gap(), e.label(text, 16.0, c.text, false)], e.slider(fraction, on_move)].spacing(4))
}

/// A row that can be chosen from a list.
fn choice<'a>(i: &Shell, name: String, about: String, on: bool, m: Message) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let mark: Piece<'_> = if on { icon(ico::CHECK, 16.0, color(c.accent)) } else { Space::new().width(16).into() };
    let cells = row![mark, container(e.label(name, 16.0, if on { c.accent } else { c.text }, on)).width(Length::Fill).clip(true), e.label(about, 14.0, c.muted, false)].spacing(12).align_y(Center).padding([0, 14]).height(40);
    e.piece(CONTROL).fill(if on { color(c.raised) } else { Color::TRANSPARENT }).hover(color(c.raised)).on_press(m).around(cells)
}

fn search<'a>(i: &Shell, hint: &'static str, on_submit: Message) -> Piece<'a> {
    entry(i, "choice", hint, &i.set.typed, false, |q| send(Event::Typed(q)), on_submit)
}

/// Pictures to choose from, in rows of three, with the one in use marked.
fn photos<'a>(i: &Shell, all: &[wallpapers::Wallpaper], current: Option<&PathBuf>, on_press: impl Fn(&wallpapers::Wallpaper) -> Message) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let mut rows = column![].spacing(10);
    for trio in all.chunks(3) {
        let mut cells = row![].spacing(10);
        for f in trio {
            let photo: Piece<'_> = match i.thumbnails.get(&f.path) {
                Some(h) => iced::widget::image(h.clone()).width(Length::Fill).height(104).content_fit(iced::ContentFit::Cover).into(),
                None => container(Space::new()).width(Length::Fill).height(104).into(),
            };
            let mark = if Some(&f.path) == current { color(c.accent) } else { Color::TRANSPARENT };
            cells = cells.push(e.piece(Shape(4.0, 0.0)).fill(mark).hover(color(c.line)).on_press(on_press(f)).around(container(photo).padding(3)));
        }
        for _ in trio.len()..3 {
            cells = cells.push(gap());
        }
        rows = rows.push(cells);
    }
    rows.into()
}

fn themes(i: &Shell) -> Piece<'_> {
    let (e, c, a) = (&i.e, &i.e.theme.colors, &i.e.settings);
    // In rows of three, like the wallpapers.
    let button = |t: &drg_core::theme::Theme| -> Piece<'_> {
        let current = t.id == e.theme.id;
        let cells = container(e.label(tr(&t.title), 17.0, if current { c.accent } else { c.text }, true)).center_x(Length::Fill).center_y(54);
        e.piece(CONTROL).fill(color(if current { c.raised } else { c.panel })).hover(color(c.raised)).on_press(Message::Save(Setting::Word("theme", t.id.clone()))).around(cells)
    };
    let mut all = column![].spacing(8);
    for trio in i.themes.chunks(3) {
        let mut cells = row![].spacing(8);
        for n in 0..3 {
            cells = cells.push(trio.get(n).map_or_else(gap, button));
        }
        all = all.push(cells);
    }

    let current = wallpapers::current(&e.theme, a);
    let rows = photos(i, &wallpapers::of(&e.theme), current.as_ref().map(|f| &f.path), |f| Message::Save(Setting::Wallpaper(f.file.clone())));

    let on_boot = |now: OnBoot, key: &'static str| {
        let button = |name: &'static str, on: bool, value: &str| small_button(i, name, on, Message::Save(Setting::Word(key, value.into())));
        row![button(t("Fixed"), now == OnBoot::Fixed, "fixed"), button(t("Random"), now == OnBoot::Random, "random")].spacing(8)
    };
    column![
        whole(i, Opt::Theme, all),
        whole(i, Opt::Wallpaper, column![e.label(Opt::Wallpaper.name(), 16.0, c.text, true), rows].spacing(10)),
        e.theme.from_wallpaper.then(|| note(i, t("This theme takes its colors from the picture you choose."), false)),
        note(i, tf("They are the pictures in ~/Documents/wallpapers/{}. The ones you put there show up here.", &[&e.theme.id]), false),
        card(i, vec![choices(i, Opt::WallpaperEvery, WALLPAPER_EVERY.map(|m| (if m == 0 { t("Off").to_owned() } else { format!("{m} min") }, a.wallpaper_every == m, Message::Save(Setting::Number("wallpaper_every", m.into())))).into()),
            at(i, Opt::BootWallpaper, line(i, Opt::BootWallpaper.name(), on_boot(a.boot_wallpaper, "boot_wallpaper")))]),
        card(i, std::iter::once(at(i, Opt::BootTheme, line(i, Opt::BootTheme.name(), on_boot(a.boot_theme, "boot_theme")))).chain((a.boot_theme == OnBoot::Random).then(|| choices(i, Opt::Rotation, i.themes.iter().map(|t| (tr(&t.title).to_owned(), a.rotates(t), Message::Save(Setting::Rotation(t.id.clone(), !a.rotates(t))))).collect()))).collect()),
        card(i, vec![told_switch(i, Opt::MailStyle, t("It changes when Thunderbird opens again"))]),
    ]
    .spacing(14)
    .into()
}

fn trial<'a>(i: &Shell, t_: &Trial) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let left = t_.until.saturating_duration_since(Instant::now()).as_secs() + 1;
    let text = column![e.label(t("Does it look right?"), 17.0, c.text, true), e.label(tf("If you say nothing, it goes back in {} s.", &[&left]), 15.0, c.muted, false)].spacing(4);
    let cells = row![text, gap(), small_button(i, t("Go back"), false, send(Event::Back)), small_button(i, t("Keep it"), true, send(Event::Keep))].spacing(8).align_y(Center).padding(16);
    e.piece(CONTROL).fill(color(c.raised)).around(cells)
}

/// `1.5`, without endless decimals.
fn short(v: f64) -> String {
    let text = format!("{v:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if i18n::decimal_comma() { text.replace('.', ",") } else { text.to_owned() }
}

fn draft(i: &Shell, m: &Monitor) -> Draft {
    i.set.drafts.get(&m.name).cloned().unwrap_or_else(|| Draft::of(m))
}

/// The monitors as they stand on the desk.
fn plan<'a>(i: &Shell, chosen: &str) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let all = &i.set.now.monitors;
    let label = |m: &Monitor| if m.model.is_empty() { m.name.clone() } else { m.model.clone() };
    let items: Vec<Item> = all
        .iter()
        .map(|m| (m, draft(i, m)))
        .filter(|(_, d)| !d.copies)
        .map(|(m, d)| Item { name: m.name.clone(), label: label(m), area: d.area(), turns: d.transform % 4, chosen: m.name == chosen })
        .collect();
    let about = if items.len() > 1 { t("Drag them to where they are on your desk. The arrow turns them.") } else { t("The arrow turns it.") };
    let copies = items.len() < all.len();
    let mut rows = column![e.label(Opt::Monitors.name(), 17.0, c.text, true), arrange::drawing(e, items, PLAN, |a| send(Event::Plan(a)))].spacing(10);
    // The buttons come and go beside the hint, so that nothing below jumps.
    let mut answers = row![container(note(i, about, false)).width(Length::Fill)].spacing(8).height(42).align_y(Center);
    let (is_saved, changed) = (all.iter().any(|m| saved(i, m).is_some()), is_changed(i));
    if is_saved {
        answers = answers.push(small_button(i, t("Automatic"), false, send(Event::Automatic)));
    }
    if changed {
        answers = answers.push(small_button(i, t("Apply"), true, send(Event::Try)));
    }
    rows = rows.push(answers);
    if copies {
        // Those that copy another have no place in the drawing.
        rows = rows.push(buttons(i, t("Which one to change"), all.iter().map(|m| (label(m), m.name == chosen, send(Event::Plan(Act::Choose(m.name.clone()))))).collect()));
    }
    rows.into()
}

fn monitor<'a>(i: &Shell, m: &Monitor) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let d = draft(i, m);
    let step = |o: Opt, value: String, part: Part, many: bool| -> Piece<'a> {
        let value = container(e.label(value, 16.0, c.text, true)).center_x(150);
        if !many {
            return at(i, o, line(i, o.name(), container(value).center_y(40)));
        }
        let button = |t: &'static str, by: i32| e.button(container(e.label(t, 20.0, c.text, true)).center_x(40).center_y(40), false, send(Event::Step(m.name.clone(), part, by)));
        at(i, o, line(i, o.name(), row![button("‹", -1), value, button("›", 1)].align_y(Center)))
    };
    let mut all = column![
        inset(row![e.label(format!("{} {}", m.make, m.model).trim().to_owned(), 17.0, c.text, true), gap(), e.label(m.name.clone(), 15.0, c.muted, false)].align_y(Center)),
        step(Opt::Resolution, format!("{} × {}", d.size.0, d.size.1), Part::Size, m.sizes().len() > 1),
        step(Opt::Rate, format!("{} Hz", short(f64::from(d.rate))), Part::Rate, m.rates(d.size).len() > 1),
        step(Opt::Scale, format!("{} ×", short(d.scale)), Part::Scale, true),
    ];
    if let [first, _, ..] = &i.set.now.monitors[..] && first.name != m.name {
        all = all.push(at(i, Opt::Mirror, line(i, Opt::Mirror.name(), on_off(i, d.copies, send(Event::Copy(m.name.clone(), !d.copies))))));
    }
    // With one alone, or a copy of another, there is nothing to keep still.
    if !m.is_mirror() && i.set.now.monitors.iter().filter(|m| !m.is_mirror()).count() > 1 {
        let on = is_fixed(i, m);
        all = all.push(at(i, Opt::Fixed, line(i, Opt::Fixed.name(), on_off(i, on, send(Event::Fix(m.name.clone(), !on))))));
        all = all.push(on.then(|| inset(note(i, t("Workspaces 1 to 10 change the other one. To bring a window here, drag it or press Super + Ctrl + arrows."), false))));
    }
    all.into()
}

fn night_light(i: &Shell) -> Piece<'_> {
    let a = &i.e.settings;
    // Following the sun and always on are two settings; together they would make no sense.
    let to = |name: &str, on: bool, m: Message| (name.to_owned(), on, m);
    let set = |light: bool, sun: bool| Message::Night(light, sun);
    let (fixed, sun) = (a.night_light && !a.night_by_sun, a.night_by_sun);
    let mut all = vec![choices(i, Opt::Night, vec![to(t("Off"), !fixed && !sun, set(false, false)), to(t("Always on"), fixed, set(true, false)), to(t("From dusk to dawn"), sun, set(false, true))])];
    if fixed || sun {
        all.push(slider(i, Opt::Warmth, format!("{} K", a.night_warmth), f32::from(6000 - a.night_warmth) / 3500.0, Message::NightWarmth));
    }
    if sun {
        let about = match &a.place {
            Some(p) => tf("It warms up little by little with the sun of {}.", &[&p.name]),
            None => t("From 20:00 to 7:00. With a city in Language and region, it follows its sun.").to_owned(),
        };
        all.push(inset(note(i, about, false)));
    }
    card(i, all)
}

fn screen(i: &Shell) -> Piece<'_> {
    let (a, now) = (&i.e.settings, &i.set.now);
    let mut all = column![].spacing(16);
    let light = match now.light {
        Some(v) => slider(i, Opt::Brightness, format!("{:.0}%", v * 100.0), v, |v| send(Event::Light(Light::Screen, v))),
        None => inset(note(i, t("The brightness of this screen is changed with its own buttons."), false)),
    };
    // One that has been unplugged is no longer the one chosen.
    let chosen = now.monitors.iter().find(|m| Some(&m.name) == i.set.chosen.as_ref()).or(now.monitors.first());
    if let Some(m) = chosen {
        all = all.push(whole(i, Opt::Monitors, plan(i, &m.name))).push(card(i, vec![monitor(i, m)]));
    }
    all = all.push(card(i, vec![light]));
    let known: BTreeSet<&String> = a.screens.keys().chain(&a.fixed_screens).collect();
    let away: Vec<_> = known.into_iter().filter(|k| !now.monitors.iter().any(|m| m.name == ***k || m.key(&now.monitors) == ***k)).collect();
    if !away.is_empty() && !now.monitors.is_empty() {
        all = all.push(i.e.label(t("Remembered, not plugged in"), 16.0, i.e.theme.colors.text, true));
        for k in away {
            let name = container(i.e.label(k.trim_start_matches("desc:").to_owned(), 16.0, i.e.theme.colors.muted, false)).width(Length::Fill).clip(true);
            all = all.push(row![name, small_button(i, t("Forget"), false, send(Event::Forget(k.clone())))].spacing(12).align_y(Center));
        }
    }
    all.into()
}

fn saver(i: &Shell) -> Piece<'_> {
    let a = &i.e.settings;
    let lock = |m: u16| if m == 0 { t("With it").to_owned() } else { tf("+{} min", &[&m]) };
    card(i, vec![
        choices(i, Opt::Screensaver, SCREENSAVER.map(|m| (format!("{m} min"), a.screensaver == m, Message::Save(Setting::Number("screensaver", m.into())))).into()),
        choices(i, Opt::LockAfter, LOCK_AFTER.map(|m| (lock(m), a.lock_after == m, Message::Save(Setting::Number("lock_after", m.into())))).into()),
    ])
}

fn motion(i: &Shell) -> Piece<'_> {
    let a = &i.e.settings;
    let word = |key: &'static str, name: &str, on: bool, value: &str| (name.to_owned(), on, Message::Save(Setting::Word(key, value.into())));
    let theme = t("As the theme does");
    let style = |v: Animations, name: &str, value: &str| word("animations", name, a.animations == v, value);
    let opacity = 100 - a.transparency;
    let look = card(i, vec![slider(i, Opt::Opacity, format!("{opacity}%"), f32::from(opacity - 60) / 40.0, Message::Opacity), switch(i, Opt::Blur)]);
    let mut all = vec![
        choices(i, Opt::Animations, vec![style(Animations::Theme, theme, "theme"), style(Animations::Smooth, t("Smooth"), "smooth"), style(Animations::Fast, t("Fast"), "fast"), style(Animations::Sharp, t("Sharp"), "sharp"), style(Animations::Off, t("None"), "off")]),
    ];
    if i.game {
        all.push(inset(note(i, t("Game mode is on: there are none until it is turned off."), false)));
    }
    if a.animations == Animations::Off {
        return column![look, card(i, all)].spacing(16).into();
    }
    let speed = a.animation_speed;
    let window = |v: Entrance, name: &str, value: &str| word("window_entrance", name, a.window_entrance == v, value);
    let travel = |v: Travel, name: &str, value: &str| word("workspace_travel", name, a.workspace_travel == v, value);
    all.extend([
        slider(i, Opt::Speed, format!("{speed}%"), f32::from(speed - 50) / 150.0, Message::Speed),
        choices(i, Opt::Entrance, vec![window(Entrance::Theme, theme, "theme"), window(Entrance::Pop, t("Growing"), "pop"), window(Entrance::Slide, t("Sliding"), "slide"), window(Entrance::Fade, t("Fading in"), "fade")]),
        choices(i, Opt::Travel, vec![travel(Travel::Theme, theme, "theme"), travel(Travel::Slide, t("Sideways"), "slide"), travel(Travel::Vertical, t("Up and down"), "vertical"), travel(Travel::Fade, t("Fading in"), "fade")]),
    ]);
    column![look, card(i, all)].spacing(16).into()
}

/// The chosen one first and, below, those that match what was typed.
fn chosen_first<'a, T>(all: &'a [T], is_chosen: impl Fn(&T) -> bool, text: impl Fn(&T) -> String, typed: &str) -> Vec<&'a T> {
    let (mut r, rest): (Vec<_>, Vec<_>) = all.iter().filter(|x| choices::matches(&text(x), typed)).partition(|x| is_chosen(x));
    r.extend(rest);
    r.truncate(MOST);
    r
}

fn keyboard(i: &Shell) -> Piece<'_> {
    let (a, now) = (&i.e.settings, &i.set.now);
    let mut all = Vec::new();
    if let Some(v) = now.keys_light {
        all.push(slider(i, Opt::KeysLight, format!("{:.0}%", v * 100.0), v, |v| send(Event::Light(Light::Keyboard, v))));
    }
    if now.mac || a.swap_mac_keys {
        all.push(told_switch(i, Opt::SwapKeys, t("Only on the Apple keyboard.")));
    }
    let hits = chosen_first(&now.layouts, |(code, _)| *code == a.keyboard, |(code, name)| format!("{code} {name}"), &i.set.typed);
    let first = hits.first().map_or(Message::Nothing, |(code, _)| Message::Save(Setting::Word("keyboard", code.clone())));
    let rows = hits.into_iter().map(|(code, name)| choice(i, name.clone(), code.clone(), *code == a.keyboard, Message::Save(Setting::Word("keyboard", code.clone()))));
    let layout = column![i.e.label(Opt::Layout.name(), 16.0, i.e.theme.colors.text, true), search(i, t("Search a layout"), first), column(rows).spacing(2)].spacing(12);
    column![(!all.is_empty()).then(|| card(i, all)), whole(i, Opt::Layout, layout)].spacing(16).into()
}

fn touchpad(i: &Shell) -> Piece<'_> {
    let mut rows = column![].spacing(2);
    for (name, job) in i.e.settings.gestures() {
        let is_open = i.set.swipe == Some(name);
        let (e, c) = (&i.e, &i.e.theme.colors);
        let cells = row![e.label(crate::grids::swipe_name(name), 16.0, c.text, false), gap(), e.label(crate::grids::job_name(job), 16.0, c.accent, true)].align_y(Center).padding([0, 14]).height(46);
        rows = rows.push(e.piece(CONTROL).fill(if is_open { color(c.raised) } else { Color::TRANSPARENT }).hover(color(c.raised)).on_press(send(Event::Swipe(name))).around(cells));
        if is_open {
            let jobs = GESTURE_JOBS.iter().map(|j| {
                let on = *j == job;
                small_button(i, crate::grids::job_name(j), on, Message::Save(Setting::Gesture(name, j)))
            });
            rows = rows.push(container(row(jobs).spacing(8).wrap()).padding(Padding { top: 8.0, bottom: 14.0, left: 14.0, right: 0.0 }));
        }
    }
    column![
        note(i, t("Choose a gesture to change what it does. They act when the fingers lift; taking them back first cancels them."), false),
        whole(i, Opt::Gestures, card(i, vec![rows.into()])),
        note(i, t("3 fingers sideways always change workspace."), false),
    ]
    .spacing(16)
    .into()
}

fn region(i: &Shell) -> Piece<'_> {
    let (e, c, now) = (&i.e, &i.e.theme.colors, &i.e.settings.language);
    let name = |code: &str| match code {
        "en" => "English".to_owned(),
        "es" => "Español".to_owned(),
        _ => code.to_owned(),
    };
    let all = i18n::all(&i.paths).into_iter().map(|l| (name(&l), l == *now, Message::Save(Setting::Word("language", l)))).collect();
    let language = column![choices(i, Opt::Language, all), inset(note(i, t("That of the desktop. Each application has its own."), false))];
    // What is chosen, and a list to change it that opens below.
    let pick = |o: Opt, list: fn(&Shell) -> Piece<'_>| {
        let is_open = i.set.picking == Some(o);
        let value = o.now(i).unwrap_or_else(|| t("None").to_owned());
        let top = line(i, o.name(), row![e.label(value, 16.0, c.accent, true), small_button(i, if is_open { t("Cancel") } else { t("Change") }, false, send(Event::Pick(o)))].spacing(14).align_y(Center));
        at(i, o, column![top, is_open.then(|| list(i))].spacing(12))
    };
    column![card(i, vec![language.into()]), card(i, vec![pick(Opt::Zone, time_zone), pick(Opt::City, city)])].spacing(16).into()
}

fn time_zone(i: &Shell) -> Piece<'_> {
    let now = &i.set.now;
    let hits = chosen_first(&now.zones, |z| Some(z) == now.zone.as_ref(), Clone::clone, &i.set.typed);
    let first = hits.first().map_or(Message::Nothing, |z| send(Event::Zone((*z).clone())));
    let rows = hits.into_iter().take(ZONES).map(|z| {
        let time = TimeZone::get(z).map(|tz| i.now.timestamp().to_zoned(tz)).map(|z| format!("{:02}:{:02}", z.hour(), z.minute())).unwrap_or_default();
        choice(i, z.replace('_', " "), time, Some(z) == now.zone.as_ref(), send(Event::Zone(z.clone())))
    });
    column![search(i, t("Search a city"), first), column(rows).spacing(2)].spacing(12).into()
}

fn city(i: &Shell) -> Piece<'_> {
    let s = &i.set;
    let place = i.e.settings.place.as_ref();
    let mut all = column![].spacing(12);
    all = all.push(search(i, t("Search a city, and Enter"), send(Event::Search)));
    if s.busy {
        all = all.push(note(i, t("One moment..."), false));
    }
    if let Some(cities) = &s.cities {
        if cities.is_empty() {
            all = all.push(note(i, t("There is no city by that name."), false));
        }
        all = all.push(column(cities.iter().map(|(p, about)| choice(i, p.name.clone(), about.clone(), Some(p) == place, send(Event::Place(Some(p.clone())))))).spacing(2));
    }
    let mut buttons = row![small_button(i, t("Find it by the internet connection"), false, send(Event::Locate))].spacing(8);
    if place.is_some() {
        buttons = buttons.push(small_button(i, t("No weather"), false, send(Event::Place(None))));
    }
    all.push(buttons.wrap()).push(note(i, t("From Open-Meteo, which only gets the coordinates of the city."), false)).into()
}

/// What was answered to WhatsApp and Telegram for good: system/webapp.py writes it.
fn answers(paths: &drg_core::paths::Paths) -> Vec<PathBuf> {
    ["whatsapp", "telegram"].iter().map(|n| paths.state.join(format!("web-{n}.json"))).filter(|f| f.exists()).collect()
}

fn privacy(i: &Shell) -> Piece<'_> {
    let c = &i.e.theme.colors;
    let mut all = Vec::new();
    match &i.camera {
        None if i.set.now.camera_waits => all.push(inset(note(i, t("This Mac has a webcam, but its driver is missing. \"Update everything\", in Updates, installs it; it may need a restart."), true))),
        None => all.push(inset(note(i, t("This computer has no webcam."), false))),
        Some(cam) => {
            let users = (!cam.users.is_empty()).then(|| inset(line(i, t("In use by"), i.e.label(cam.users.join(", "), 16.0, c.alert, true))));
            all.push(column![told_switch(i, Opt::Webcam, t("Off, no application can open it. It is off each time the computer starts, and the bar has the same switch.")), users].into());
        }
    }
    let known = !answers(&i.paths).is_empty();
    let about = if known { t("One of them has a permission that you gave for good. Taking it back counts from the next time you open it") } else { t("They ask before using the camera, the microphone or the screen") };
    let again = row![words(i, Opt::AskAgain.name(), about)].push(known.then(|| small_button(i, t("Ask me again"), false, send(Event::AskAgain)))).spacing(12).align_y(Center);
    all.push(at(i, Opt::AskAgain, again));
    column![card(i, all), note(i, t("Hyprland asks when a program captures the screen on its own. The captures of the desktop do not ask."), false)].spacing(16).into()
}

/// The name of a file and the folder it is in, as one would say it.
fn place_of(file: &Path, home: Option<&Path>) -> (String, String) {
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let folder = file.parent().unwrap_or(Path::new("/"));
    let folder = match home.and_then(|h| folder.strip_prefix(h).ok()) {
        Some(rest) => Path::new("~").join(rest),
        None => folder.to_owned(),
    };
    (name, folder.to_string_lossy().trim_end_matches('/').to_owned())
}

fn certificate(i: &Shell) -> Piece<'_> {
    let (s, e, c) = (&i.set, &i.e, &i.e.theme.colors);
    let mut all = column![note(i, t("Yours, such as the one of the FNMT, to identify yourself in Firefox and to sign with AutoFirma."), false)].spacing(16);
    let Some(found) = &s.certificates else { return all.push(note(i, t("Looking..."), false)).into() };
    if !found.loaded.is_empty() {
        let rows = found.loaded.iter().map(|name| row![icon(ico::CHECK, 16.0, color(c.accent)), container(e.label(name.clone(), 16.0, c.text, true)).width(Length::Fill).clip(true)].spacing(12).align_y(Center).padding([0, 14]).height(34).into());
        all = all.push(column![e.label(t("Already in Firefox"), 16.0, c.muted, false), column(rows)].spacing(6));
    }
    if s.done.is_some() {
        all = all.push(e.label(t("Loaded. If Firefox is open, close it and open it again."), 16.0, c.accent, true));
    }
    all = all.push(rule(i));
    if found.files.is_empty() {
        all = all.push(note(i, t("There is no .p12 or .pfx file in your folders or on a USB drive. Copy yours to your downloads and look again."), false));
    } else {
        all = all.push(note(i, t("Choose the file to load:"), false));
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let mut rows = column![].spacing(2);
        for file in &found.files {
            let is_open = s.file.as_ref() == Some(file);
            let (name, folder) = place_of(file, home.as_deref());
            rows = rows.push(choice(i, name, folder, is_open, send(Event::File(file.clone()))));
            if is_open {
                let what: Piece<'_> = if s.busy {
                    note(i, t("One moment..."), false)
                } else {
                    let field = entry(i, "password", t("Password of the file"), &s.password, true, |p| send(Event::Password(p)), send(Event::Load));
                    row![container(field).width(Length::Fill), small_button(i, t("Load"), true, send(Event::Load))].spacing(8).align_y(Center).into()
                };
                let what = column![what, s.failed.as_ref().map(|f| note(i, f.clone(), true))].spacing(8);
                rows = rows.push(container(what).padding(Padding { top: 6.0, bottom: 10.0, left: 42.0, right: 0.0 }));
            }
        }
        all = all.push(rows);
    }
    all = all.push(row![small_button(i, t("Look again"), false, send(Event::LookForCertificates))]);
    if !found.has_autofirma {
        all = all.push(rule(i)).push(missing(i, t("AutoFirma is not installed"), t("Tick it in the list, to sign from the web pages"), t("Choose"), crate::APPS));
    }
    all.into()
}

/// `today 18:05`, `3 March 18:05`.
fn when(i: &Shell, seconds: i64) -> String {
    let Ok(at) = Timestamp::from_second(seconds) else { return String::new() };
    let at = at.to_zoned(i.now.time_zone().clone());
    let time = format!("{:02}:{:02}", at.hour(), at.minute());
    if at.date() == i.now.date() { tf("today at {}", &[&time]) } else { tf("{} {} at {}", &[&at.day(), &shell::names::month(at.month() as usize - 1), &time]) }
}

/// Arch's list did not answer.
pub fn blind() -> &'static str {
    t("The list of security problems did not answer, so nobody looked for critical ones. It will try again tomorrow.")
}

/// Why the security ones are still waiting, in words.
pub fn held(u: &Updates) -> Option<String> {
    Some(match u.held.as_str() {
        "" => return None,
        "battery" => t("They wait for the charger: the battery is low.").to_owned(),
        "system" => t("They need parts of the system that go with a restart. Update everything when it suits you.").to_owned(),
        _ => t("They cannot go on their own. Update everything when it suits you.").to_owned(),
    })
}

/// Something that another program does, a terminal most times, with its button.
fn in_terminal<'a>(i: &Shell, o: Opt, about: &'static str, button: &'static str, command: &'static [&'static str]) -> Piece<'a> {
    at(i, o, missing(i, o.name(), about, button, command))
}

/// The same, for what has to be installed first.
fn missing<'a>(i: &Shell, name: &'static str, about: &'static str, button: &'static str, command: &'static [&'static str]) -> Piece<'a> {
    row![words(i, name, about), small_button(i, button, true, Message::Session(command))].spacing(12).align_y(Center).into()
}

fn backup(i: &Shell) -> Piece<'_> {
    let copies = if Path::new("/usr/bin/pika-backup").exists() {
        in_terminal(i, Opt::Copies, t("Pika Backup keeps them on another disk"), t("Open"), crate::BACKUP)
    } else {
        in_terminal(i, Opt::Copies, t("Tick Pika Backup in the list to have them"), t("Choose"), crate::APPS)
    };
    column![card(i, vec![copies]), note(i, t("The system has its own copies, from before each update: \"Go back to how it was\", in Updates. Going back does not touch your files."), false)].spacing(12).into()
}

fn pending(i: &Shell) -> Piece<'_> {
    let (e, c, u) = (&i.e, &i.e.theme.colors, &i.updates);
    let mut all = column![].spacing(16);
    let state = match (u.checked, u.pending.len()) {
        (0, _) => t("It has not looked yet.").to_owned(),
        (_, 0) => t("Everything is up to date.").to_owned(),
        (_, 1) => t("There is 1 update.").to_owned(),
        (_, n) => tf("There are {} updates.", &[&n]),
    };
    let mut words = column![e.label(state, 17.0, c.text, true)].spacing(4);
    if u.checked > 0 {
        words = words.push(e.label(tf("Checked {}", &[&when(i, u.checked)]), 15.0, c.muted, false));
    }
    let look: Piece<'_> = if i.set.busy { e.label(t("Looking..."), 16.0, c.muted, false).into() } else { small_button(i, t("Check now"), false, send(Event::Check)) };
    all = all.push(row![words, gap(), look].spacing(8).align_y(Center));
    if !u.error.is_empty() {
        all = all.push(note(i, t("The last time it could not look. It will try again tomorrow."), true));
    }
    if u.blind {
        all = all.push(note(i, blind(), true));
    }
    if u.reboot {
        all = all.push(note(i, t("Restart when it suits you, to use the new kernel."), true));
    }
    if let Some(why) = held(u) {
        all = all.push(note(i, format!("{} {why}", t("There are security updates waiting.")), true));
    }
    // Always at hand: drg itself may have a new version, and that is not in the list.
    all = all
        .push(card(i, vec![
            in_terminal(i, Opt::Update, t("Opens a terminal with drg update"), t("Update"), crate::UPDATE),
            in_terminal(i, Opt::Undo, t("With the copy that each update keeps"), t("Go back"), crate::UNDO),
        ]))
        .push(card(i, vec![switch(i, Opt::Security), switch(i, Opt::Notices)]));
    if u.installed_at > 0 {
        let names: Vec<&str> = u.installed.iter().map(|p| p.name.as_str()).collect();
        all = all.push(note(i, tf("Security, installed {}: {}", &[&when(i, u.installed_at), &names.join(", ")]), false));
    }
    if !u.pending.is_empty() {
        all = all.push(rule(i));
        // The security ones first.
        let (urgent, rest): (Vec<_>, Vec<_>) = u.pending.iter().partition(|p| !p.severity.is_empty());
        let rows = urgent.into_iter().chain(rest).map(|p| {
            let mark = if !p.severity.is_empty() { t("security") } else if p.aur { "AUR" } else { "" };
            let name = row![e.label(p.name.clone(), 15.0, c.text, true), e.label(mark, 14.0, if p.aur { c.muted } else { c.alert }, false)].spacing(10).align_y(Center);
            let versions = container(e.label(format!("{} → {}", p.old, p.new), 14.0, c.muted, false)).max_width(300).clip(true);
            row![name, gap(), versions].align_y(Center).height(30).into()
        });
        all = all.push(column(rows));
    }
    all.into()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{next, place_of, short};

    #[test]
    fn files() {
        let of = |f: &str| place_of(Path::new(f), Some(Path::new("/home/ana")));
        assert_eq!(of("/home/ana/Downloads/me.p12"), ("me.p12".into(), "~/Downloads".to_owned()));
        assert_eq!((of("/home/ana/me.p12").1, of("/run/media/ana/usb/me.p12").1), ("~".into(), "/run/media/ana/usb".to_owned()));
    }

    #[test]
    fn steps() {
        assert_eq!((next(Some(0), 3, -1), next(Some(2), 3, 1), next(Some(1), 3, 1), next(None, 3, 1)), (0, 2, 2, 0));
        assert_eq!((short(2.0), short(1.25), short(59.95)), ("2".into(), "1.25".into(), "59.95".to_owned()));
    }
}

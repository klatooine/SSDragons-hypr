//! The bar and its panels. A single program that only redraws when something changes.

mod bar;
mod calendar;
mod connect;
mod gauges;
mod grids;
mod kept;
mod panels;
mod settings;
mod switcher;
mod weather;

use std::{
    collections::HashMap,
    path::PathBuf,
    process::ExitCode,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use iced::{
    Color, Element, Event, Subscription, Task, clipboard, event,
    futures::channel::mpsc::Sender,
    keyboard,
    keyboard::key::Named,
    widget::{image::Handle, operation},
    window,
};
use iced_layershell::{
    daemon,
    reexport::{Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings, OutputOption},
    settings::{LayerShellSettings, Settings, StartMode},
    to_layer_message,
};
use shell::{
    apps::{self, App},
    files::{self, Found, Index},
    overview::{self, Overview},
    bluetooth, netbird, wifi,
    notices::{self, Notice, Reply},
    power::{self, Profile},
    tray::{self, TrayIcon, Picture, MenuItem, Request},
    clips::{self, Clip},
    devices::{self, Device},
    look::Look,
    music::{self, NowPlaying},
    feeds::{self, Workspaces, Pulse, Sound},
    latest::Latest,
    health::{self, Health},
    headset, lights, mouse,
    updates::{self, Told, Updates},
};
use jiff::{Zoned, civil::Date, tz::TimeZone};
use drg_core::{
    Failure, Res,
    agenda::Agenda,
    battery::Battery,
    mouse::Charge,
    details::{Details, Space},
    equalizer::{self, Equalizer, Gains},
    system, calc, camera::{self, Camera}, capture::{self, Recording}, game, night,
    i18n::{self, t, tf},
    apply::{self, run_quiet},
    bootimage,
    settings::{self as prefs, Place, Prefs},
    shortcuts::{self, Action},
    weather::Weather,
    wallpapers::{self, Wallpaper},
    paths::Paths,
    theme::Theme,
};

use gauges::{History, Tab};
use kept::Quiet;
use settings::{ScreenChange, Section, options::{self, Opt}};

const BAR_HEIGHT: u32 = 42;
/// Toasts that fit at once, and their size.
const MAX_TOASTS: usize = 4;
const TOAST_HEIGHT: u32 = 112;
const TOAST_GAP: u32 = 10;
const TOAST_WIDTH: u32 = 400;
/// Applications and files in the launcher.
const MAX_ROWS: usize = 8;
const MAX_KEPT: usize = 60;
/// Our own notices, out of reach of the numbers the others get.
const NOTICE_PENDING: u32 = u32::MAX;
const NOTICE_INSTALLED: u32 = u32::MAX - 1;
const NOTICE_HELD: u32 = u32::MAX - 2;
/// Those of the calendar take turns, right below.
const NOTICE_EVENTS: std::ops::Range<u32> = u32::MAX - 1000..NOTICE_HELD;
/// About the health of the computer: the firmware, the disks and the room left in them.
const NOTICE_HEALTH: std::ops::Range<u32> = u32::MAX - 1100..NOTICE_EVENTS.start;
/// Asks for the password and shows how it goes.
const UPDATE: &[&str] = &["kitty", "--hold", "--title", drg_core::NAME, "drg", "update"];
/// Asks before each one.
const FIRMWARE: &[&str] = &["kitty", "--hold", "--title", drg_core::NAME, "drg", "firmware"];
/// Back to a copy from before an update.
const UNDO: &[&str] = &["kitty", "--hold", "--title", drg_core::NAME, "drg", "undo"];
/// The copies of the files, which going back does not touch.
const BACKUP: &[&str] = &["pika-backup"];
/// The questions of the installer about the applications.
const APPS: &[&str] = &["kitty", "--title", drg_core::NAME, "drg", "install"];
/// All of its questions.
const INSTALLER: &[&str] = &["kitty", "--title", drg_core::NAME, "sh", "-c", "bash \"${DRG_REPO:-$(readlink -f ~/.config/hypr)/..}/install.sh\"; read -r _"];

type Piece<'a> = Element<'a, Message>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Panel {
    Launcher,
    /// All the applications, on the whole screen.
    Apps,
    /// The workspaces, on the whole screen too.
    Workspaces,
    /// The windows, while Alt + Tab lasts. Hyprland keeps the keys.
    Switcher,
    Calendar,
    System,
    Weather,
    Settings,
    Sound,
    Power,
    Notices,
    Battery,
    Wifi,
    Bluetooth,
    Netbird,
    Clipboard,
    Help,
    Menu,
}

impl Panel {
    fn of(name: &str) -> Option<Self> {
        Some(match name {
            "launcher" => Self::Launcher,
            "menu" => Self::Apps,
            "workspaces" => Self::Workspaces,
            "calendar" => Self::Calendar,
            "weather" => Self::Weather,
            "sound" | "music" => Self::Sound,
            "settings" => Self::Settings,
            "power" => Self::Power,
            "notices" => Self::Notices,
            "battery" => Self::Battery,
            "wifi" => Self::Wifi,
            "bluetooth" => Self::Bluetooth,
            "netbird" => Self::Netbird,
            "clipboard" => Self::Clipboard,
            "help" => Self::Help,
            _ => return None,
        })
    }
}

/// A change in the settings, ready to be saved.
#[derive(Debug, Clone)]
enum Setting {
    /// What a swipe does, by its name in the settings.
    Gesture(&'static str, &'static str),
    /// The keys of some shortcuts, by their name. `None`: the usual ones.
    Shortcuts(Vec<(String, Option<String>)>),
    /// These three, by the name they have in the file.
    Word(&'static str, String),
    Number(&'static str, i64),
    Flag(&'static str, bool),
    /// For the theme in use.
    Wallpaper(String),
    Place(Option<Place>),
    Screens(Vec<ScreenChange>),
    /// The monitors that workspaces do not change.
    Fixed(Vec<String>),
    /// Whether that theme takes its turn when they are random.
    Rotation(String, bool),
}

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
enum Message {
    Workspaces(Workspaces),
    /// The installed ones, with the icons that are not drawings.
    Apps(Vec<App>, HashMap<PathBuf, Handle>),
    /// The list of the files, and what was found in it for what was typed.
    Index(Option<Arc<Index>>),
    Files(String, Vec<Found>),
    Clips(Vec<Clip>),
    Sound(Sound),
    Pulse(Pulse),
    Order(String),
    Toggle(Panel),
    Close,
    WindowClosed(window::Id),
    KeyPress(Named),
    GoTo(String),
    Typed(String),
    Submit,
    Launch(App),
    OpenFile(Found),
    /// In its folder.
    ShowFile(Found),
    Month(i32),
    Day(Date),
    Agenda(Arc<Agenda>),
    /// `feeds::OUTPUT` or `feeds::INPUT`.
    Volume(&'static str, f32),
    Mute(&'static str),
    Equalizer(Equalizer),
    /// Which one, and its decibels.
    Band(usize, f64),
    /// Shows the bands of the equalizer, or hides them.
    Advanced,
    Game,
    /// Both from the slider, from 0 to 1.
    Opacity(f32),
    Speed(f32),
    Save(Setting),
    Session(&'static [&'static str]),
    Set(settings::Event),
    /// Opens the settings there, or closes them if they already were.
    Settings(Section),
    /// Opens the settings at an option.
    Option(Opt),
    Weather(Option<Weather>),
    Updates(Updates),
    Health(health::Update),
    Thumbnail(PathBuf, Handle),
    Overview(Option<Overview>),
    WindowPicture(String, Handle),
    Switching(feeds::Switching),
    Switchable(Option<((f32, f32), Vec<overview::Open>)>),
    /// That window was clicked. `None`: outside.
    Pick(Option<String>),
    /// Leaves for that workspace.
    Leave(String),
    Opened(window::Id),
    Notice(notices::Update),
    ClickNotice(u32),
    DismissNotice(u32),
    ClearNotices,
    /// Those of a single application.
    ClearApp(String),
    Quiet(Quiet),
    /// Always on, and following the sun.
    Night(bool, bool),
    NightWarmth(f32),
    Sweep,
    NowPlaying(Option<NowPlaying>),
    Control(&'static str),
    Link(connect::Event),
    Devices(Vec<Device>),
    UseDevice(Device),
    Details(Details),
    Battery(Option<Battery>),
    /// That of a wireless mouse.
    Mouse(Option<Charge>),
    Headset(Option<headset::Now>),
    Lights(Option<lights::Now>),
    Power(Profile),
    Camera(Option<Camera>),
    SwitchCamera(bool),
    /// Opens the system panel there, or closes it if it already was.
    Look(Tab),
    Tab(Tab),
    Tray(tray::Update),
    TrayIcon(TrayIcon),
    TrayMenu(TrayIcon),
    ChooseMenu(TrayIcon, i32),
    Paste(Clip),
    ForgetClip(Clip),
    ClearClips,
    Nothing,
}

struct Kept {
    notice: Notice,
    arrived_at: Zoned,
    /// While it is in view. `None` inside: until it is dismissed.
    until: Option<Option<Instant>>,
    new: bool,
}

/// What the brief notice at the bottom shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shows {
    Output,
    Input,
    Brightness(u8),
    Quiet(bool),
}

/// The brief notice of the volume or the brightness.
struct Osd {
    id: window::Id,
    shows: Shows,
    until: Instant,
}

struct Shell {
    paths: Paths,
    e: Look,
    themes: Vec<Theme>,
    workspaces: Workspaces,
    sound: Sound,
    pulse: Pulse,
    now: Zoned,
    open: Option<(window::Id, Panel)>,
    q: String,
    chosen: usize,
    apps: Vec<App>,
    /// The icons of the apps that are not drawings, by file.
    app_photos: HashMap<PathBuf, Handle>,
    uses: HashMap<String, u32>,
    index: Option<Arc<Index>>,
    /// The list of the files is being made.
    indexing: bool,
    /// What was typed when they were looked for, and the files found.
    files: (String, Vec<Found>),
    month: i32,
    dates: calendar::Dates,
    thumbnails: HashMap<PathBuf, Handle>,
    /// The ones asked for, with the size of the file: half a copy comes out wrong, and
    /// is tried again once it grows.
    asked: HashMap<PathBuf, u64>,
    /// How long the wallpaper has been there, if they take turns.
    turn: wallpapers::Turn,
    /// What is in each workspace, while they are in view.
    overview: Option<Overview>,
    /// The one behind the workspaces.
    wallpaper: Option<PathBuf>,
    /// How each window looked the last time, by its number.
    window_pictures: HashMap<String, Handle>,
    switcher: switcher::State,
    touchpad: bool,
    /// The bands of the equalizer are in view.
    advanced: bool,
    set: settings::State,
    weather: Option<Weather>,
    updates: Updates,
    health: Health,
    spaces: Vec<Space>,
    /// They take turns, as those of the calendar.
    health_notices: u32,
    /// Only if it was changed here: the system takes a while to notice.
    zone: Option<TimeZone>,
    notices: Vec<Kept>,
    /// As they are on disk.
    written: Vec<kept::Old>,
    reply_tx: Option<Sender<Reply>>,
    quiet: Quiet,
    toasts: Option<window::Id>,
    closing: Vec<window::Id>,
    osd: Option<Osd>,
    now_playing: Option<NowPlaying>,
    links: connect::Links,
    devices: Vec<Device>,
    tab: Tab,
    details: Option<Details>,
    /// `None`: not read yet.
    battery: Option<Option<Battery>>,
    /// The battery of the mouse. `None`: it is off, or there is none.
    mouse: Option<Charge>,
    /// `None`: none is plugged in.
    headset: Option<headset::Now>,
    /// `None`: OpenRGB is not installed.
    lights: Option<lights::Now>,
    history: History,
    tray: Vec<TrayIcon>,
    photos: HashMap<usize, Handle>,
    request_tx: Option<Sender<Request>>,
    menu: Option<(TrayIcon, Vec<MenuItem>)>,
    clips: Vec<Clip>,
    shortcuts: Vec<Action>,
    game: bool,
    recording: Option<Recording>,
    /// `None`: there is none.
    camera: Option<Camera>,
    /// The night light there is, in kelvin. `None` outside: not known yet.
    night: Option<Option<u16>>,
}

impl Shell {
    fn time(&self) -> Zoned {
        let now = Zoned::now();
        self.zone.as_ref().map_or_else(|| now.clone(), |z| now.with_time_zone(z.clone()))
    }

    /// The theme or the settings of the lights may be others.
    fn tell_lights(&self) {
        lights::wish(drg_core::lights::Wish::new(&self.e.settings, &self.e.theme));
    }
}

fn main() -> ExitCode {
    match prepare().and_then(|(r, t, e)| open(r, t, e).map_err(|e| Failure(format!("Cannot open the shell: {e}")))) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn prepare() -> Res<(Paths, Vec<Theme>, Look)> {
    let paths = Paths::from_env()?;
    let (themes, current, settings) = apply::load(&paths)?;
    Ok((paths, themes, Look::new(current, settings)))
}

fn open(paths: Paths, themes: Vec<Theme>, e: Look) -> Result<(), iced_layershell::Error> {
    let boot_fn = move || {
        let i = Shell {
            uses: read_uses(&paths),
            paths: paths.clone(),
            e: e.clone(),
            themes: themes.clone(),
            workspaces: Workspaces { active: 1, occupied: vec![], guests: vec![] },
            sound: Sound::default(),
            pulse: Pulse::default(),
            now: Zoned::now(),
            open: None,
            q: String::new(),
            chosen: 0,
            apps: Vec::new(),
            app_photos: HashMap::new(),
            index: None,
            indexing: false,
            files: Default::default(),
            month: 0,
            dates: calendar::Dates::load(&paths),
            thumbnails: HashMap::new(),
            asked: HashMap::new(),
            turn: wallpapers::Turn::default(),
            overview: None,
            wallpaper: None,
            window_pictures: HashMap::new(),
            switcher: switcher::State::default(),
            touchpad: false,
            advanced: false,
            set: settings::State::default(),
            weather: None,
            updates: Updates::default(),
            health: Health::default(),
            spaces: Vec::new(),
            health_notices: 0,
            zone: None,
            notices: kept::load(&paths),
            written: Vec::new(),
            reply_tx: None,
            quiet: Quiet::load(&paths),
            toasts: None,
            closing: Vec::new(),
            osd: None,
            now_playing: None,
            links: connect::Links::default(),
            devices: Vec::new(),
            tab: Tab::Cpu,
            details: None,
            battery: None,
            mouse: None,
            headset: None,
            lights: None,
            history: History::default(),
            tray: Vec::new(),
            photos: HashMap::new(),
            request_tx: None,
            menu: None,
            clips: Vec::new(),
            shortcuts: Vec::new(),
            game: false,
            recording: capture::recording(),
            camera: None,
            night: None,
        };
        // So that they are there the first time they are looked for.
        (i, look_for_apps(HashMap::new()))
    };
    daemon(boot_fn, || "drg-bar".to_owned(), update, view)
        .subscription(watch)
        .style(|_, t| iced::theme::Style { background_color: Color::TRANSPARENT, text_color: t.palette().text })
        .settings(Settings {
            fonts: shell::look::fonts(),
            antialiasing: true,
            layer_settings: LayerShellSettings {
                anchor: Anchor::Top | Anchor::Left | Anchor::Right,
                layer: Layer::Top,
                size: Some((0, BAR_HEIGHT)),
                exclusive_zone: BAR_HEIGHT as i32,
                keyboard_interactivity: KeyboardInteractivity::None,
                start_mode: StartMode::AllScreens,
                ..Default::default()
            },
            ..Default::default()
        })
        .run()
}

fn watch(i: &Shell) -> Subscription<Message> {
    let mut all = vec![
        Subscription::run(feeds::from_hyprland).map(Message::Workspaces),
        Subscription::run(feeds::from_switcher).map(Message::Switching),
        Subscription::run(feeds::from_audio).map(Message::Sound),
        Subscription::run(feeds::from_camera).map(Message::Camera),
        Subscription::run(feeds::from_sensors).map(Message::Pulse),
        Subscription::run(|| feeds::from_socket("shell")).map(Message::Order),
        Subscription::run(notices::watch).map(Message::Notice),
        Subscription::run(tray::watch).map(Message::Tray),
        Subscription::run(mouse::watch).map(Message::Mouse),
        Subscription::run(headset::watch).map(Message::Headset),
        Subscription::run(lights::watch).map(Message::Lights),
        Subscription::run(music::watch).map(Message::NowPlaying),
        Subscription::run(feeds::from_agenda).map(Message::Agenda),
        Subscription::run(updates::watch).map(Message::Updates),
        Subscription::run(health::watch).map(Message::Health),
        window::close_events().map(Message::WindowClosed),
        window::open_events().map(Message::Opened),
    ];
    if let Some(p) = &i.e.settings.place {
        // Another city, another watch.
        let place = (p.name.clone(), p.latitude.to_bits(), p.longitude.to_bits());
        all.push(Subscription::run_with(place, |(name, a, b)| feeds::from_weather(Place { name: name.clone(), latitude: f64::from_bits(*a), longitude: f64::from_bits(*b) })).map(Message::Weather));
    }
    if i.set.is_trying() {
        all.push(iced::time::every(Duration::from_millis(500)).map(|_| Message::Set(settings::Event::Tick)));
    }
    if i.recording.is_some() {
        // So that its time goes by.
        all.push(iced::time::every(Duration::from_secs(1)).map(|_| Message::Nothing));
    }
    if i.osd.is_some() || i.notices.iter().any(|a| matches!(a.until, Some(Some(_)))) {
        all.push(iced::time::every(Duration::from_millis(250)).map(|_| Message::Sweep));
    }
    if i.open.is_some() && i.set.keys.is_listening() {
        // These keys are for the shortcut, not for the panel.
        all.push(settings::listen());
    } else if i.open.is_some() {
        all.push(event::listen_with(|e, _, _| match e {
            Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(k @ (Named::Escape | Named::ArrowDown | Named::ArrowUp | Named::ArrowLeft | Named::ArrowRight | Named::Enter)), .. }) => Some(Message::KeyPress(k)),
            _ => None,
        }));
    }
    if is_open(i, Panel::Settings) {
        all.push(settings::watch_typing());
    }
    match i.open {
        Some((_, Panel::System)) => all.push(Subscription::run(feeds::from_details).map(Message::Details)),
        Some((_, Panel::Battery)) => all.push(Subscription::run(feeds::from_battery).map(Message::Battery)),
        Some((_, Panel::Wifi)) => all.push(Subscription::run(wifi::watch).map(|w| Message::Link(connect::Event::Wifi(w)))),
        Some((_, Panel::Bluetooth)) => all.push(Subscription::run(bluetooth::watch).map(|b| Message::Link(connect::Event::Bluetooth(b)))),
        Some((_, Panel::Netbird)) => all.push(Subscription::run(netbird::watch).map(|n| Message::Link(connect::Event::Netbird(n)))),
        Some((_, Panel::Settings)) if i.set.section == Section::Printers => all.push(settings::watch_printers()),
        Some((_, Panel::Sound)) => all.push(Subscription::run(devices::watch).map(Message::Devices)),
        _ => {}
    }
    Subscription::batch(all)
}

/// The bar does not wait for it: there are hundreds of files to read.
fn look_for_apps(mut photos: HashMap<PathBuf, Handle>) -> Task<Message> {
    let look = move || {
        let all = apps::all();
        for r in all.iter().filter_map(|a| a.icon.as_ref()).filter(|r| r.extension().is_none_or(|e| e != "svg")) {
            if !photos.contains_key(r) && let Some(h) = photo(&Picture::Photo(r.clone())) {
                photos.insert(r.clone(), h);
            }
        }
        (all, photos)
    };
    Task::perform(feeds::job(look), |r| r.map_or(Message::Nothing, |(all, photos)| Message::Apps(all, photos)))
}

/// Anew each time the launcher opens, unless it is still on it.
fn list_files(i: &mut Shell) -> Task<Message> {
    if std::mem::replace(&mut i.indexing, true) {
        return Task::none();
    }
    Task::perform(feeds::job(Index::of_home), |x| Message::Index(x.flatten().map(Arc::new)))
}

fn look_for_files(i: &Shell) -> Task<Message> {
    let (Some(index), true) = (i.index.clone(), files::is_enough(&i.q) && is_open(i, Panel::Launcher)) else { return Task::none() };
    let q = i.q.clone();
    Task::perform(feeds::job(move || (index.find(&q, MAX_ROWS), q)), |r| r.map_or(Message::Nothing, |(all, q)| Message::Files(q, all)))
}

fn read_uses(r: &Paths) -> HashMap<String, u32> {
    let text = std::fs::read_to_string(r.state.join("uses")).unwrap_or_default();
    text.lines().filter_map(|l| l.split_once('\t')).filter_map(|(n, a)| Some((a.to_owned(), n.parse().ok()?))).collect()
}

fn open_panel(i: &mut Shell, p: Panel) -> Task<Message> {
    let id = window::Id::unique();
    i.open = Some((id, p));
    (i.q, i.chosen, i.month) = (String::new(), 0, 0);
    i.files = Default::default();
    // Alt + Tab also goes over what is full screen, and takes no keys.
    let (layer, keyboard) = if p == Panel::Switcher { (Layer::Overlay, KeyboardInteractivity::None) } else { (Layer::Top, KeyboardInteractivity::Exclusive) };
    let new = Task::done(Message::NewLayerShell {
        id,
        settings: NewLayerShellSettings {
            size: Some((0, 0)),
            layer,
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            exclusive_zone: Some(0),
            margin: None,
            keyboard_interactivity: keyboard,
            output_option: OutputOption::None,
            events_transparent: false,
            namespace: Some("drg-panel".into()),
        },
    });
    let extra_task = match p {
        Panel::Workspaces => {
            i.overview = None;
            let current = wallpapers::current(&i.e.theme, &i.e.settings);
            i.wallpaper = current.as_ref().map(|w| w.path.clone());
            let look = Task::perform(feeds::job(overview::look), |o| Message::Overview(o.flatten()));
            Task::batch([look, shrink_all(i, current.into_iter().collect())])
        }
        // Those of the last time are in view meanwhile.
        Panel::Launcher => Task::batch([look_for_apps(i.app_photos.clone()), list_files(i)]),
        Panel::Apps => look_for_apps(i.app_photos.clone()),
        Panel::Clipboard => {
            Task::perform(feeds::job(clips::all), |c| c.map_or(Message::Nothing, Message::Clips))
        }
        Panel::Help => {
            read_shortcuts(i);
            i.touchpad = system::has_touchpad();
            Task::none()
        }
        Panel::Notices => {
            for a in &mut i.notices {
                (a.new, a.until) = (false, None);
            }
            layout_toasts(i)
        }
        Panel::Calendar => {
            calendar::look(i);
            Task::none()
        }
        Panel::Settings => {
            read_shortcuts(i);
            i.touchpad = system::has_touchpad();
            Task::batch([settings::load(i), look_for_apps(i.app_photos.clone()), thumbnails(i), settings::look_for(i, i.set.section)])
        }
        _ => Task::none(),
    };
    new.chain(extra_task)
}

/// From the configuration of Hyprland itself, so they are never out of date.
fn read_shortcuts(i: &mut Shell) {
    i.shortcuts = shortcuts::all(&i.paths).unwrap_or_else(|e| {
        eprintln!("{e}");
        Vec::new()
    });
}

/// The ones of the configuration, and those that were added to open an application.
fn all_shortcuts(i: &Shell) -> Vec<Action> {
    let mut all = shortcuts::of_apps(&i.e.settings.shortcuts, |file| i.apps.iter().find(|a| a.file == file).map(|a| a.name.clone()));
    all.extend(i.shortcuts.iter().cloned());
    all
}

/// Opens, stretches or closes the toast window depending on how many there are.
fn layout_toasts(i: &mut Shell) -> Task<Message> {
    kept::save(i);
    let n = i.notices.iter().filter(|a| a.until.is_some()).count().min(MAX_TOASTS) as u32;
    if n == 0 {
        return i.toasts.take().map_or_else(Task::none, |id| shut(i, id));
    }
    let size = (TOAST_WIDTH, n * TOAST_HEIGHT + (n - 1) * TOAST_GAP);
    if let Some(id) = i.toasts {
        return Task::done(Message::SizeChange { id, size });
    }
    let id = window::Id::unique();
    i.toasts = Some(id);
    Task::done(Message::NewLayerShell { id, settings: popup(size, Anchor::Top | Anchor::Right, (12, 14, 0, 0), false, "drg-toast") })
}

fn popup(size: (u32, u32), anchor: Anchor, margin: (i32, i32, i32, i32), deaf: bool, name: &str) -> NewLayerShellSettings {
    NewLayerShellSettings {
        size: Some(size),
        layer: Layer::Overlay,
        anchor,
        exclusive_zone: Some(0),
        margin: Some(margin),
        keyboard_interactivity: KeyboardInteractivity::None,
        output_option: OutputOption::None,
        events_transparent: deaf,
        namespace: Some(name.into()),
    }
}

fn show_osd(i: &mut Shell, shows: Shows) -> Task<Message> {
    let until = Instant::now() + Duration::from_millis(1500);
    if let Some(c) = &mut i.osd {
        (c.shows, c.until) = (shows, until);
        return Task::none();
    }
    let id = window::Id::unique();
    i.osd = Some(Osd { id, shows, until });
    Task::done(Message::NewLayerShell { id, settings: popup((340, 60), Anchor::Bottom, (0, 0, 90, 0), true, "drg-toast") })
}

fn reply(i: &mut Shell, r: Reply) {
    if let Some(tx) = &mut i.reply_tx {
        let _ = tx.try_send(r);
    }
}

fn ask(i: &mut Shell, p: Request) {
    if let Some(tx) = &mut i.request_tx {
        let _ = tx.try_send(p);
    }
}

const THUNDERBIRD: &str = "Thunderbird";

fn show_mail() {
    thread::spawn(|| run_quiet("hyprctl", &["dispatch", "require('mail').show"]));
}

fn arrive(i: &mut Shell, notice: Notice) -> Task<Message> {
    let watching = i.open.is_some_and(|(_, p)| p == Panel::Notices);
    // With "do not disturb" only the urgent ones pop up; the rest wait in the list.
    let pops_up = !watching && (!(i.quiet.is_on() || i.game) || notice.urgente);
    let until = pops_up.then(|| notice.lasts.map(|ms| Instant::now() + Duration::from_millis(ms)));
    let new = Kept { notice, arrived_at: i.time(), until, new: !watching };
    match i.notices.iter_mut().find(|a| a.notice.id == new.notice.id) {
        Some(a) => *a = new,
        None => i.notices.insert(0, new),
    }
    i.notices.truncate(MAX_KEPT);
    layout_toasts(i)
}

/// Prepares them in another thread the first time they are needed.
fn thumbnails(i: &mut Shell) -> Task<Message> {
    let mut all = wallpapers::of(&i.e.theme);
    if i.set.section == Section::Startup {
        all.extend(bootimage::own(&i.paths));
    }
    shrink_all(i, all)
}

fn shrink_all(i: &mut Shell, mut missing: Vec<Wallpaper>) -> Task<Message> {
    missing.retain(|f| {
        let size = std::fs::metadata(&f.path).map_or(0, |m| m.len());
        i.asked.insert(f.path.clone(), size) != Some(size)
    });
    Task::run(feeds::spread(missing, shrink), |(path, h)| Message::Thumbnail(path, h))
}

fn shrink(f: Wallpaper) -> Option<(PathBuf, Handle)> {
    let mut reader = image::ImageReader::open(&f.path).ok()?.with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(16384), Some(16384));
    reader.limits(limits);
    let m = reader.decode().ok()?.resize_to_fill(520, 276, image::imageops::FilterType::Triangle).into_rgba8();
    Some((f.path, Handle::from_rgba(m.width(), m.height(), m.into_raw())))
}

/// Closes a window. Until it is gone there is nothing in it.
fn shut(i: &mut Shell, id: window::Id) -> Task<Message> {
    i.closing.push(id);
    window::close(id)
}

fn close_panel(i: &mut Shell) -> Task<Message> {
    i.menu = None;
    i.history.closed();
    connect::closed(&mut i.links);
    i.set.closed();
    i.open.take().map_or_else(Task::none, |(id, _)| shut(i, id))
}

fn found(i: &Shell) -> Vec<&App> {
    // All of them, in order until something is typed.
    if i.open.is_some_and(|(_, p)| p == Panel::Apps) {
        return apps::find(&i.apps, &i.q, |n| if i.q.trim().is_empty() { 0 } else { i.uses.get(n).copied().unwrap_or(0) });
    }
    let mut v = apps::find(&i.apps, &i.q, |n| i.uses.get(n).copied().unwrap_or(0));
    // They give way to the files, but not all of them.
    v.truncate((MAX_ROWS - i.files.1.len()).clamp(4, 6));
    v
}

/// A row of the launcher.
#[derive(Debug, Clone, PartialEq)]
enum Row {
    /// The result of what was typed.
    Sum(String),
    App(App),
    /// One of the options of the settings.
    Option(Opt),
    File(Found),
}

fn rows(i: &Shell) -> Vec<Row> {
    let mut all: Vec<Row> = calc::solve(&i.q, i18n::decimal_comma()).map(Row::Sum).into_iter().collect();
    let apps = found(i);
    let options = options::find_few(i, &i.q);
    let left = MAX_ROWS.saturating_sub(apps.len() + options.len());
    all.extend(apps.into_iter().cloned().map(Row::App));
    all.extend(options.into_iter().map(Row::Option));
    all.extend(i.files.1.iter().take(left).cloned().map(Row::File));
    all
}

/// Changes what there is to choose from. The chosen one stays chosen, if one before it
/// came or went.
fn keep_chosen(i: &mut Shell, change: impl FnOnce(&mut Shell)) {
    if is_open(i, Panel::Apps) {
        let chosen = found(i).get(i.chosen).map(|a| (*a).clone());
        change(i);
        i.chosen = chosen.and_then(|c| found(i).iter().position(|a| **a == c)).unwrap_or(0);
    } else if is_open(i, Panel::Launcher) {
        let chosen = rows(i).into_iter().nth(i.chosen);
        change(i);
        i.chosen = chosen.and_then(|c| rows(i).iter().position(|r| *r == c)).unwrap_or(0);
    } else {
        change(i);
    }
}

fn is_open(i: &Shell, panel: Panel) -> bool {
    i.open.is_some_and(|(_, p)| p == panel)
}

/// Keeps it and lets it be heard. Only the sound changes: Hyprland and the rest need not
/// hear about it, and the bar does not wait.
fn put_equalizer(i: &Shell) {
    static PUT: Latest<(Paths, Equalizer, Gains)> = Latest::new();
    let s = &i.e.settings;
    PUT.run((i.paths.clone(), s.equalizer, s.equalizer_bands), |(paths, which, bands)| {
        if let Err(e) = prefs::set_equalizer(&paths, which, &bands).and_then(|prefs| equalizer::put(&paths, &prefs)) {
            eprintln!("{e}");
        }
    });
}

fn save(i: &mut Shell, a: Setting) -> Res<()> {
    static APPLY: Latest<Paths> = Latest::new();
    if matches!(a, Setting::Flag("night_light" | "night_by_sun", _)) {
        night::forget(&i.paths);
    }
    let r = &i.paths;
    match a {
        Setting::Gesture(name, job) => prefs::update(r, &["gestures", name], job),
        Setting::Shortcuts(all) => prefs::set_shortcuts(r, &all),
        Setting::Word(key, v) => prefs::update(r, &[key], v),
        Setting::Number(key, v) => prefs::update(r, &[key], v),
        Setting::Flag(key, v) => prefs::update(r, &[key], v),
        Setting::Wallpaper(file) => prefs::update(r, &["wallpapers", &i.e.theme.id], file),
        Setting::Place(p) => prefs::set_place(r, p.as_ref()),
        Setting::Screens(all) => {
            for s in all {
                if s.name != s.key {
                    prefs::set_screen(r, &s.name, None)?;
                }
                prefs::set_screen(r, &s.key, s.screen.as_ref())?;
            }
            Prefs::load(r)
        }
        Setting::Fixed(all) => prefs::set_fixed(r, &all),
        Setting::Rotation(id, v) => prefs::update(r, &["rotation", &id], v),
    }?;
    reload(i)?;
    // It is on its way with everything else.
    i.night = Some(night::now(&i.paths, &i.e.settings));
    // Hyprland and the terminal are told without making the bar wait for them.
    APPLY.run(i.paths.clone(), |paths| {
        if let Err(e) = apply::apply(&paths) {
            eprintln!("{e}");
        }
    });
    Ok(())
}

/// What the daily look at the updates found, if it is news.
fn tell_updates(i: &mut Shell, u: Updates) -> Task<Message> {
    let file = i.paths.state.join("updates-told");
    let mut told = Told::load(&file);
    let before = told.clone();
    let news = updates::news(&u, &mut told, &i.time().date().to_string(), i.e.settings.update_notices);
    if told != before {
        told.save(&file);
    }
    let own = |id: u32, title: String, body: String, urgente: bool| Notice { id, app: t("Updates").into(), title, body, urgente, lasts: Some(if urgente { 20_000 } else { 10_000 }), answers: false, fraction: None };
    let mut all = Vec::new();
    if news.pending {
        let names: Vec<&str> = u.pending.iter().map(|p| p.name.as_str()).take(6).collect();
        let more = if u.pending.len() > names.len() { "..." } else { "" };
        let title = if u.pending.len() == 1 { t("There is 1 update.").to_owned() } else { tf("There are {} updates.", &[&u.pending.len()]) };
        all.push(own(NOTICE_PENDING, title, format!("{}{more}", names.join(", ")), false));
    }
    if news.installed {
        let names: Vec<&str> = u.installed.iter().map(|p| p.name.as_str()).collect();
        all.push(own(NOTICE_INSTALLED, t("Security updates installed").into(), names.join(", "), false));
    }
    if news.held && let Some(why) = settings::held(&u) {
        all.push(own(NOTICE_HELD, t("There are security updates waiting.").into(), why, true));
    }
    if news.blind {
        all.push(own(NOTICE_HELD, t("Security updates were not checked").into(), settings::blind().into(), false));
    }
    i.updates = u;
    Task::batch(all.into_iter().map(|n| arrive(i, n)).collect::<Vec<_>>())
}

/// What was found out about the health of the computer, if it is news.
fn tell_health(i: &mut Shell, u: health::Update) -> Task<Message> {
    let file = i.paths.state.join("health-told");
    let mut told = health::Told::load(&file);
    let before = told.clone();
    let mut all: Vec<(String, String, bool)> = Vec::new();
    match u {
        health::Update::Health(h) => {
            for d in told.disks(&h, &i.time().date().to_string()) {
                let title = if d.state == health::State::Failing { t("A disk is about to break") } else { t("A disk is not well") };
                all.push((title.to_owned(), format!("{}. {}", settings::health::name(d), settings::health::in_short(d)), d.state > health::State::Worn));
            }
            if i.e.settings.update_notices {
                let news: Vec<&str> = told.firmware(&h).iter().map(|f| f.name.as_str()).collect();
                if !news.is_empty() {
                    all.push((t("There is new firmware").to_owned(), news.join(", "), false));
                }
            }
            i.health = h;
        }
        health::Update::Spaces(s) => {
            for (s, room) in told.spaces(&s) {
                let title = if room == health::Room::Out { t("There is hardly any space left") } else { t("Little space left") };
                all.push((title.to_owned(), format!("{}: {}. {}", settings::health::place(s), settings::health::free(s), settings::health::no_room(room)), room == health::Room::Out));
            }
            i.spaces = s;
        }
    }
    if told != before {
        told.save(&file);
    }
    let tasks: Vec<_> = all
        .into_iter()
        .map(|(title, body, urgente)| {
            i.health_notices = (i.health_notices + 1) % (NOTICE_HEALTH.end - NOTICE_HEALTH.start);
            arrive(i, Notice { id: NOTICE_HEALTH.start + i.health_notices, app: t("Computer health").into(), title, body, urgente, lasts: Some(if urgente { 20_000 } else { 10_000 }), answers: false, fraction: None })
        })
        .collect();
    Task::batch(tasks)
}

/// The night light follows the sun; what changed is said just once.
fn follow_the_sun(i: &mut Shell) {
    static PUT: Latest<Option<u16>> = Latest::new();
    let now = night::now(&i.paths, &i.e.settings);
    if i.night != Some(now) {
        i.night = Some(now);
        PUT.run(now, night::put);
    }
}

/// The next wallpaper of the theme, when its time comes. Not in the middle of a game: then
/// it waits for the end.
fn take_turns(i: &mut Shell) {
    static PUT: Latest<Paths> = Latest::new();
    if i.game || !i.turn.is_over(&i.e.theme, &i.e.settings, Instant::now()) {
        return;
    }
    let Some(next) = wallpapers::next(&i.e.theme, &i.e.settings) else { return };
    if wallpapers::current(&i.e.theme, &i.e.settings).as_ref() == Some(&next) {
        return; // there is only one
    }
    match prefs::update(&i.paths, &["wallpapers", &i.e.theme.id], next.file) {
        // The bar hears about it like everybody else, once the picture has been looked at.
        Ok(_) => PUT.run(i.paths.clone(), |paths| {
            if let Err(e) = apply::wallpaper(&paths) {
                eprintln!("{e}");
            }
        }),
        Err(e) => eprintln!("{e}"),
    }
}

fn set_quiet(i: &mut Shell, quiet: Quiet) {
    i.quiet = quiet;
    quiet.save(&i.paths);
}

fn reload(i: &mut Shell) -> Res<()> {
    let (themes, current, settings) = apply::load(&i.paths)?;
    (i.themes, i.e) = (themes, Look::new(current, settings));
    i.game = game::is_on(&i.paths);
    i.tell_lights();
    Ok(())
}

fn update(i: &mut Shell, m: Message) -> Task<Message> {
    match m {
        Message::Workspaces(e) => i.workspaces = e,
        Message::Apps(all, photos) => keep_chosen(i, |i| (i.apps, i.app_photos) = (all, photos)),
        Message::Index(index) => {
            i.indexing = false;
            if index.is_some() {
                i.index = index;
            }
            return look_for_files(i);
        }
        // What was typed may have changed meanwhile.
        Message::Files(q, all) if q == i.q && is_open(i, Panel::Launcher) => {
            // The best one is chosen until the arrows say otherwise.
            if i.chosen == 0 { i.files = (q, all) } else { keep_chosen(i, |i| i.files = (q, all)) }
        }
        Message::Clips(c) => i.clips = c,
        Message::Sound(s) => {
            let before = std::mem::replace(&mut i.sound, s);
            let in_view = i.open.is_some_and(|(_, p)| p == Panel::Sound);
            if before != Sound::default() && !in_view {
                if s.output != before.output {
                    return show_osd(i, Shows::Output);
                }
                // A microphone that has just been plugged in is no news.
                if s.input.is_some() && before.input.is_some() && s.input != before.input {
                    return show_osd(i, Shows::Input);
                }
            }
        }
        Message::Pulse(p) => {
            i.history.add(&p.reading, p.battery.map(|b| b.0));
            // The animated wallpaper stops without the charger, and goes on with it.
            if i.e.settings.animated_wallpaper && matches!((i.pulse.battery, p.battery), (Some((_, before)), Some((_, now))) if before != now) {
                thread::spawn(|| apply::tell("wallpaper", "reload"));
            }
            (i.pulse, i.now) = (p, i.time());
            if i.quiet != i.quiet.at(i.now.timestamp().as_second()) {
                set_quiet(i, Quiet::Off);
            }
            follow_the_sun(i);
            take_turns(i);
            let reminders = calendar::remind(i);
            // A picture added to the folder shows up while looking.
            if i.open.is_some_and(|(_, p)| p == Panel::Settings) && matches!(i.set.section, Section::Themes | Section::Startup) {
                return Task::batch([reminders, thumbnails(i)]);
            }
            return reminders;
        }
        Message::Opened(id) => {
            if i.open.is_some_and(|(a, p)| a == id && matches!(p, Panel::Launcher | Panel::Apps | Panel::Clipboard | Panel::Power)) {
                return operation::focus("search");
            }
            if i.open == Some((id, Panel::Settings)) {
                let aimed = i.set.aim.map_or_else(Task::none, |(o, _)| settings::aim(i, o));
                return Task::batch([operation::focus(settings::SEARCH), aimed]);
            }
        }
        Message::Notice(notices::Update::Ready(tx)) => i.reply_tx = Some(tx),
        Message::Notice(notices::Update::Arrived(a)) => return arrive(i, a),
        Message::Notice(notices::Update::Withdrawn(id)) => {
            i.notices.retain(|a| a.notice.id != id);
            reply(i, Reply::Closed(id, 3));
            return layout_toasts(i);
        }
        Message::ClickNotice(id) => {
            if NOTICE_EVENTS.contains(&id) {
                i.notices.retain(|a| a.notice.id != id);
                let place = layout_toasts(i);
                let closing = close_panel(i);
                return Task::batch([place, closing.chain(open_panel(i, Panel::Calendar))]);
            }
            if id >= NOTICE_HELD || NOTICE_HEALTH.contains(&id) {
                i.notices.retain(|a| a.notice.id != id);
                let place = layout_toasts(i);
                i.set.section = if id >= NOTICE_HELD { Section::Updates } else { Section::Health };
                let closing = close_panel(i);
                return Task::batch([place, closing.chain(open_panel(i, Panel::Settings))]);
            }
            let answers = i.notices.iter().any(|a| a.notice.id == id && a.notice.answers);
            if answers && i.notices.iter().any(|a| a.notice.id == id && a.notice.app == THUNDERBIRD) {
                show_mail();
            }
            i.notices.retain(|a| a.notice.id != id);
            reply(i, if answers { Reply::Clicked(id) } else { Reply::Closed(id, 2) });
            let place = layout_toasts(i);
            // If it opens its program, the panel is in the way.
            return if answers { Task::batch([place, close_panel(i)]) } else { place };
        }
        Message::DismissNotice(id) => {
            i.notices.retain(|a| a.notice.id != id);
            reply(i, Reply::Closed(id, 2));
            return layout_toasts(i);
        }
        Message::ClearNotices => {
            for a in std::mem::take(&mut i.notices) {
                reply(i, Reply::Closed(a.notice.id, 2));
            }
            return layout_toasts(i);
        }
        Message::ClearApp(app) => {
            let (gone, stay) = std::mem::take(&mut i.notices).into_iter().partition(|a| a.notice.app == app);
            i.notices = stay;
            for a in gone {
                reply(i, Reply::Closed(a.notice.id, 2));
            }
            return layout_toasts(i);
        }
        Message::Quiet(q) => set_quiet(i, q),
        Message::Sweep => {
            let now = Instant::now();
            let mut expired = false;
            for a in i.notices.iter_mut().filter(|a| matches!(a.until, Some(Some(t)) if t <= now)) {
                a.until = None;
                expired = true;
            }
            let closing = match i.osd.take_if(|c| c.until <= now) {
                Some(c) => shut(i, c.id),
                None => Task::none(),
            };
            return if expired { Task::batch([closing, layout_toasts(i)]) } else { closing };
        }
        Message::NowPlaying(s) => i.now_playing = s,
        Message::Control(what) => {
            if let Some(s) = &i.now_playing {
                music::send_command(s, what);
            }
        }
        Message::Link(e) => return connect::update(&mut i.links, e),
        Message::Devices(d) => i.devices = d,
        Message::UseDevice(d) => devices::choose(&d),
        Message::Details(d) => {
            i.history.add_details(&d);
            i.details = Some(d);
        }
        Message::Battery(b) => i.battery = Some(b),
        Message::Mouse(m) => i.mouse = m,
        Message::Headset(h) => i.headset = h,
        Message::Lights(l) => i.lights = l,
        Message::Power(p) => {
            if let Some(power) = &mut i.pulse.power {
                power.now = p;
            }
            thread::spawn(move || power::choose(p).inspect_err(|e| eprintln!("{e}")));
        }
        Message::Camera(c) => i.camera = c,
        Message::SwitchCamera(on) => {
            let change = move || {
                if let Err(e) = camera::switch(on) {
                    eprintln!("{e}");
                }
                camera::look()
            };
            return Task::perform(feeds::job(change), |c| c.map_or(Message::Nothing, Message::Camera));
        }
        Message::Tab(tab) => i.tab = tab,
        Message::Look(tab) => {
            let is_open = i.open.is_some_and(|(_, p)| p == Panel::System);
            if !is_open || i.tab == tab {
                i.tab = tab;
                return Task::done(Message::Toggle(Panel::System));
            }
            i.tab = tab;
        }
        Message::Set(e) => return settings::update(i, e),
        Message::Settings(section) => {
            let is_open = i.open.is_some_and(|(_, p)| p == Panel::Settings);
            if is_open && i.set.section != section {
                return settings::update(i, settings::Event::Go(section));
            }
            i.set.section = section;
            return Task::done(Message::Toggle(Panel::Settings));
        }
        Message::Option(o) => {
            let closing = close_panel(i);
            i.set.section = o.section();
            // Until its page is in view.
            i.set.aim = Some((o, Instant::now() + Duration::from_secs(5)));
            return closing.chain(open_panel(i, Panel::Settings));
        }
        Message::Weather(w) => i.weather = w,
        Message::Updates(u) => return tell_updates(i, u),
        Message::Health(u) => return tell_health(i, u),
        Message::Tray(tray::Update::Ready(tx)) => i.request_tx = Some(tx),
        Message::Tray(tray::Update::Icons(v)) => {
            i.photos = v.iter().enumerate().filter_map(|(n, b)| Some((n, photo(&b.picture)?))).collect();
            i.tray = v;
        }
        Message::Tray(tray::Update::Menu(icon, options)) => {
            let closing = close_panel(i);
            i.menu = Some((icon, options));
            return closing.chain(open_panel(i, Panel::Menu));
        }
        // Its window may be out of sight, and it can't bring it back: hypr/mail.lua.
        Message::TrayIcon(b) if b.title.ends_with(THUNDERBIRD) => show_mail(),
        Message::TrayIcon(b) => ask(i, Request::Open(b)),
        Message::TrayMenu(b) => ask(i, Request::Menu(b)),
        Message::ChooseMenu(b, n) => {
            ask(i, Request::Choose(b, n));
            return close_panel(i);
        }
        Message::Paste(x) => {
            thread::spawn(move || clips::restore(&x).inspect_err(|e| eprintln!("{e}")));
            return close_panel(i);
        }
        Message::ForgetClip(x) => {
            i.clips.retain(|c| *c != x);
            let forget = move || {
                if let Err(e) = clips::delete(&x) {
                    eprintln!("{e}");
                }
                clips::all()
            };
            return Task::perform(feeds::job(forget), |c| c.map_or(Message::Nothing, Message::Clips));
        }
        Message::ClearClips => {
            i.clips.clear();
            thread::spawn(|| run_quiet("cliphist", &["wipe"]));
        }
        Message::Order(o) if o == "reload" => {
            if let Err(e) = reload(i) {
                eprintln!("{e}");
            }
        }
        // "drg lock" has just locked the screen.
        Message::Order(o) if o == "locked" => lights::locked(),
        // Its settings are others: "drg headset" wrote them.
        Message::Order(o) if o == "headset-changed" => {
            headset::changed();
            return settings::look_for(i, Section::Headset);
        }
        Message::Order(o) if o.starts_with("launch ") => {
            let file = &o["launch ".len()..];
            // It may have been installed after the last look.
            let app = i.apps.iter().find(|a| a.file == file).cloned().or_else(|| apps::all().into_iter().find(|a| a.file == file));
            match app {
                Some(a) => return Task::done(Message::Launch(a)),
                None => eprintln!("{file} is not installed."),
            }
        }
        Message::Order(o) if o == "recording" => i.recording = capture::recording(),
        Message::Order(o) if o == "quiet" => {
            let on = !i.quiet.is_on();
            set_quiet(i, if on { Quiet::Always } else { Quiet::Off });
            return show_osd(i, Shows::Quiet(on));
        }
        Message::Order(o) if o.starts_with("brightness ") => {
            if let Ok(n) = o["brightness ".len()..].parse::<u8>() {
                return show_osd(i, Shows::Brightness(n.min(100)));
            }
        }
        Message::Order(o) => {
            let which = Tab::of(&o).map(Message::Look).or_else(|| Section::of(&o).map(Message::Settings)).or_else(|| Panel::of(&o).map(Message::Toggle));
            return which.map_or_else(Task::none, Task::done);
        }
        Message::Toggle(p) => {
            let same = i.open.is_some_and(|(_, q)| q == p);
            let closing = close_panel(i);
            return if same { closing } else { closing.chain(open_panel(i, p)) };
        }
        Message::Close => return close_panel(i),
        Message::WindowClosed(id) => {
            i.closing.retain(|c| *c != id);
            if i.open.is_some_and(|(a, _)| a == id) {
                i.open = None;
            }
            if i.toasts == Some(id) {
                i.toasts = None;
            }
            if i.osd.as_ref().is_some_and(|c| c.id == id) {
                i.osd = None;
            }
        }
        Message::KeyPress(k) if is_open(i, Panel::Settings) => {
            return match k {
                Named::Escape if i.set.is_looking() => settings::update(i, settings::Event::Look(String::new())),
                Named::Escape => close_panel(i),
                Named::ArrowDown => settings::update(i, settings::Event::Choose(1)),
                Named::ArrowUp => settings::update(i, settings::Event::Choose(-1)),
                _ => Task::none(),
            };
        }
        Message::KeyPress(Named::Escape) => return close_panel(i),
        Message::KeyPress(k) if i.open.is_some_and(|(_, p)| matches!(p, Panel::Apps | Panel::Workspaces | Panel::Power)) => return grids::key(i, k),
        // Whoever has a field gets its own Enter.
        Message::KeyPress(Named::Enter | Named::ArrowLeft | Named::ArrowRight) => {}
        Message::KeyPress(k) => {
            let in_clips = i.open.is_some_and(|(_, p)| p == Panel::Clipboard);
            let n = if in_clips { panels::matching_clips(i).len() } else { rows(i).len() };
            i.chosen = if k == Named::ArrowDown { (i.chosen + 1).min(n.saturating_sub(1)) } else { i.chosen.saturating_sub(1) };
        }
        Message::GoTo(n) => feeds::go_to(n),
        Message::Typed(q) => {
            (i.q, i.chosen) = (q.chars().take(200).collect(), 0);
            if i.open.is_some_and(|(_, p)| p == Panel::Apps) {
                return grids::scroll(0);
            }
            // Those that are still right stay in view while it looks again.
            let typed = i.q.clone();
            i.files.1.retain(|f| f.matches(&typed));
            return look_for_files(i);
        }
        Message::Submit => {
            if i.open.is_some_and(|(_, p)| p == Panel::Power) {
                let which = panels::matching_exits(&i.q).get(i.chosen).map(|x| x.3);
                return which.map_or_else(Task::none, |command| Task::done(Message::Session(command)));
            }
            if i.open.is_some_and(|(_, p)| p == Panel::Clipboard) {
                let which = panels::matching_clips(i).get(i.chosen).map(|c| (*c).clone());
                return which.map_or_else(Task::none, |c| Task::done(Message::Paste(c)));
            }
            if is_open(i, Panel::Launcher) {
                return match rows(i).into_iter().nth(i.chosen) {
                    Some(Row::Sum(r)) => Task::batch([clipboard::write(r), close_panel(i)]),
                    Some(Row::App(a)) => Task::done(Message::Launch(a)),
                    Some(Row::Option(o)) => Task::done(Message::Option(o)),
                    Some(Row::File(f)) => Task::done(Message::OpenFile(f)),
                    None => Task::none(),
                };
            }
            if let Some(a) = found(i).get(i.chosen) {
                return Task::done(Message::Launch((*a).clone()));
            }
        }
        Message::Launch(a) => {
            match a.open() {
                Ok(()) => {
                    *i.uses.entry(a.name).or_default() += 1;
                    let list: String = i.uses.iter().map(|(a, n)| format!("{n}\t{a}\n")).collect();
                    // The disk may take its time, and the panel is still open.
                    static WRITE: Latest<(PathBuf, String)> = Latest::new();
                    WRITE.run((i.paths.state.join("uses"), list), |(file, list)| drop(drg_core::paths::write_file(&file, &list)));
                }
                Err(e) => eprintln!("{e}"),
            }
            return close_panel(i);
        }
        Message::OpenFile(f) => {
            // Asking which program opens it takes a moment.
            let apps = i.apps.clone();
            thread::spawn(move || f.open(&apps).unwrap_or_else(|e| eprintln!("{e}")));
            return close_panel(i);
        }
        Message::ShowFile(f) => {
            thread::spawn(move || f.show().unwrap_or_else(|e| eprintln!("{e}")));
            return close_panel(i);
        }
        Message::Month(n) => {
            i.month += n;
            calendar::look(i);
        }
        Message::Day(d) => i.dates.chosen = Some(d),
        Message::Agenda(a) => {
            i.dates.set(a);
            calendar::look(i);
        }
        Message::Volume(which, v) => {
            match (which, &mut i.sound.input) {
                (feeds::INPUT, Some(input)) => input.volume = v,
                (feeds::INPUT, None) => return Task::none(),
                _ => i.sound.output.volume = v,
            }
            thread::spawn(move || run_quiet("wpctl", &["set-volume", which, &format!("{v:.2}")]));
        }
        Message::Mute(which) => {
            thread::spawn(move || run_quiet("wpctl", &["set-mute", which, "toggle"]));
        }
        Message::Equalizer(e) => {
            i.e.settings.equalizer = e;
            put_equalizer(i);
        }
        Message::Band(n, gain) => {
            let s = &mut i.e.settings;
            if s.equalizer.gains(&s.equalizer_bands)[n] == gain {
                return Task::none();
            }
            // Touching any other one makes it yours, from where it was.
            s.equalizer_bands = s.equalizer.gains(&s.equalizer_bands);
            s.equalizer_bands[n] = gain;
            s.equalizer = Equalizer::Custom;
            put_equalizer(i);
        }
        Message::Advanced => i.advanced = !i.advanced,
        Message::Game => {
            let (paths, on) = (i.paths.clone(), !i.game);
            i.game = on;
            thread::spawn(move || {
                if let Err(e) = game::set(&paths, on) {
                    eprintln!("{e}");
                }
            });
        }
        Message::Opacity(v) => {
            let t = 40 - (v * 40.0).round() as i64;
            if t != i64::from(i.e.settings.transparency) {
                return Task::done(Message::Save(Setting::Number("transparency", t)));
            }
        }
        Message::Speed(v) => {
            // In steps of ten.
            let s = 50 + (v * 15.0).round() as i64 * 10;
            if s != i64::from(i.e.settings.animation_speed) {
                return Task::done(Message::Save(Setting::Number("animation_speed", s)));
            }
        }
        Message::Night(light, sun) => {
            for (key, v) in [("night_light", light), ("night_by_sun", sun)] {
                if let Err(e) = save(i, Setting::Flag(key, v)) {
                    eprintln!("{e}");
                }
            }
        }
        Message::NightWarmth(v) => {
            // In steps of a hundred, the warmest on the right.
            let k = 6000 - (v * 35.0).round() as i64 * 100;
            if k != i64::from(i.e.settings.night_warmth) {
                return Task::done(Message::Save(Setting::Number("night_warmth", k)));
            }
        }
        Message::Save(a) => {
            if let Err(e) = save(i, a) {
                eprintln!("{e}");
            }
            if i.open.is_some_and(|(_, p)| p == Panel::Settings) {
                return thumbnails(i);
            }
        }
        Message::Session(command) => {
            if let [program, args @ ..] = command {
                thread::spawn(move || run_quiet(program, args));
            }
            return close_panel(i);
        }
        Message::Overview(o) => {
            // Closed before it was known.
            if !i.open.is_some_and(|(_, p)| p == Panel::Workspaces) {
                return Task::none();
            }
            let Some(o) = o else { return close_panel(i) };
            overview::tidy(&mut i.window_pictures, &o);
            i.chosen = o.workspaces.iter().position(|w| w.active).unwrap_or(0);
            let ids = o.workspaces.iter().flat_map(|w| &w.windows).map(|w| w.id.clone()).collect();
            i.overview = Some(o);
            return Task::run(overview::pictures(ids), |(id, h)| Message::WindowPicture(id, h));
        }
        Message::Switching(s) => return switcher::go(i, s),
        Message::Switchable(all) => return switcher::fill(i, all),
        Message::Pick(id) => switcher::pick(id),
        Message::WindowPicture(id, h) => {
            i.window_pictures.insert(id, h);
        }
        Message::Leave(workspace) => {
            feeds::go_to(workspace);
            return close_panel(i);
        }
        Message::Thumbnail(path, h) => {
            i.thumbnails.insert(path, h);
        }
        _ => {}
    }
    Task::none()
}

fn photo(m: &Picture) -> Option<Handle> {
    match m {
        Picture::Raw(w, h, d) => Some(Handle::from_rgba(*w, *h, d.clone())),
        Picture::Photo(r) => {
            let i = image::ImageReader::open(r).ok()?.with_guessed_format().ok()?.decode().ok()?.thumbnail(128, 128).into_rgba8();
            Some(Handle::from_rgba(i.width(), i.height(), i.into_raw()))
        }
        _ => None,
    }
}

fn view(i: &Shell, id: window::Id) -> Piece<'_> {
    match (&i.open, &i.osd) {
        (Some((a, p)), _) if *a == id => panels::view(i, *p),
        (_, Some(c)) if c.id == id => panels::osd(i, c.shows),
        _ if i.toasts == Some(id) => panels::toasts(i),
        _ if i.closing.contains(&id) => panels::gap(),
        _ => bar::bar(i),
    }
}

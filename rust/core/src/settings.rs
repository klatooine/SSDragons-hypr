use std::{collections::BTreeMap, fs, io::ErrorKind};

use serde::Deserialize;
use toml_edit::{DocumentMut, Item, Table, value};

use crate::{Failure, Res, at, equalizer::{self, Equalizer, Gains}, lights::Glow, mouse::{self, Choice}, paths::{self, Paths}, shortcuts::Keys, theme::Theme};

/// What happens with the theme, or with its wallpaper, when the computer boots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnBoot {
    /// The one that was chosen.
    Fixed,
    /// A different one each time. Wallpapers only ever come from their own theme.
    Random,
}

/// How windows move, if not as the theme does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Animations {
    #[default]
    Theme,
    Smooth,
    Fast,
    Sharp,
    Off,
}

/// How a window appears.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Entrance {
    #[default]
    Theme,
    Pop,
    Slide,
    Fade,
}

/// How one workspace gives way to another.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Travel {
    #[default]
    Theme,
    Slide,
    Vertical,
    Fade,
}

/// Where the weather is asked for.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

/// What was chosen for a monitor, by what it is (`desc:Dell Inc. U2720Q 123`), so that it
/// does not matter where it is plugged in, or by its connector: `eDP-1`, `DP-1`...
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    /// `2560x1440@143.86`
    pub mode: String,
    pub scale: f64,
    /// Where its corner is among the others, `1920x0`, or `mirror:eDP-1` to show the same as
    /// that one. Older versions wrote a side: `right`, `left`, `up`, `down`. Without it,
    /// Hyprland decides.
    #[serde(default)]
    pub position: Option<String>,
    /// How it is turned, with Hyprland's numbers: 1 is on its right side, 2 upside down and
    /// 3 on its left side. From 4 to 7, the same as in a mirror.
    #[serde(default)]
    pub transform: u8,
}

/// The sides that older versions wrote.
pub const SIDES: [&str; 4] = ["left", "right", "up", "down"];

/// Minutes offered for the screensaver, and for the lock counted from it.
pub const SCREENSAVER: [u16; 3] = [5, 10, 15];
pub const LOCK_AFTER: [u16; 3] = [0, 5, 10];

/// The swipes on the touchpad whose job can be chosen, and what each one does if nobody says.
/// Three fingers sideways always change workspace: hypr/gestures.lua.
pub const GESTURES: [(&str, &str); 6] = [("three_up", "apps"), ("three_down", "workspaces"), ("four_up", "maximize"), ("four_down", "terminal"), ("four_left", "nothing"), ("four_right", "nothing")];
/// What they can do.
pub const GESTURE_JOBS: [&str; 10] = ["nothing", "apps", "workspaces", "launcher", "terminal", "maximize", "fullscreen", "close", "notices", "settings"];

/// Minutes offered for each wallpaper, when they take turns. 0: they do not.
pub const WALLPAPER_EVERY: [u16; 3] = [0, 15, 30];

/// What the person chooses. An empty file is fine: everything has a default.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Prefs {
    /// `en`, or the name of a file in `i18n`.
    pub language: String,
    /// Keyboard layout, as Hyprland and XKB name it.
    pub keyboard: String,
    pub theme: String,
    pub boot_theme: OnBoot,
    pub boot_wallpaper: OnBoot,
    /// Minutes until the next wallpaper of the same theme: 15 or 30. 0: it stays.
    pub wallpaper_every: u16,
    /// Which themes take part in the random one, if not as each theme says.
    pub rotation: BTreeMap<String, bool>,
    /// From 0 (opaque) to 40.
    pub transparency: u8,
    pub blur: bool,
    /// Idle minutes until the screensaver: 5, 10 or 15.
    pub screensaver: u16,
    /// Minutes from the screensaver to the lock. 0: both at once.
    pub lock_after: u16,
    /// Uses the animated scene of the theme as the wallpaper too.
    pub animated_wallpaper: bool,
    /// Watts of the board, disks and fans, which cannot be measured.
    pub other_watts: u16,
    pub animations: Animations,
    /// 100 is the normal speed; 200, twice as fast.
    pub animation_speed: u16,
    pub window_entrance: Entrance,
    pub workspace_travel: Travel,
    /// Warmer light, to rest the eyes.
    pub night_light: bool,
    /// It comes and goes with the sun of the city of the weather. Wins over the one above.
    pub night_by_sun: bool,
    /// Kelvin: the lower, the warmer.
    pub night_warmth: u16,
    /// How the sound comes out.
    pub equalizer: Equalizer,
    /// What each band goes up or down in the one made by hand, in decibels.
    pub equalizer_bands: Gains,
    /// Swaps the key next to the 1 and the one next to the left Shift on the Apple keyboard.
    pub swap_mac_keys: bool,
    /// The page follows the finger on the wheel. The touchpad always does.
    pub invert_mouse_scroll: bool,
    /// From 0, the slowest, to 100.
    pub mouse_speed: u8,
    /// The faster the hand, the further the pointer goes.
    pub mouse_acceleration: bool,
    /// The two buttons of the mouse, swapped.
    pub left_handed: bool,
    /// The DPI that are at hand in the settings.
    pub mouse_dpis: Vec<u16>,
    /// The DPI and the polling rate of the mice that let drg choose them, by the name of their
    /// file in devices/mice. Without it, the profile kept in the mouse decides.
    pub mice: BTreeMap<String, Choice>,
    /// The same, while there is a game.
    pub game_mice: BTreeMap<String, Choice>,
    /// What the lights of the computer (RGB) shine with: theme, off or a color.
    pub lights: Glow,
    /// Of 100.
    pub lights_brightness: u8,
    /// While the screen is locked.
    pub lights_off_locked: bool,
    /// While the computer sleeps, and when it shuts down.
    pub lights_off_asleep: bool,
    /// The parts that do not follow the rest, by their name in OpenRGB.
    pub light_parts: BTreeMap<String, Glow>,
    /// How many lights are plugged into each connector: `<part> / <connector>`.
    pub light_sizes: BTreeMap<String, u32>,
    /// Of the ones in `GESTURES`, those that were changed.
    pub gestures: BTreeMap<String, String>,
    /// The keys of the actions that were changed, by their name in hypr/shortcuts.lua:
    /// `Super + Shift + M`, or nothing for none.
    pub shortcuts: BTreeMap<String, String>,
    /// Installs critical security updates on its own.
    pub security_updates: bool,
    /// Thunderbird takes the look of the theme.
    pub mail_style: bool,
    /// Tells once a day about the rest.
    pub update_notices: bool,
    pub place: Option<Place>,
    pub screens: BTreeMap<String, Screen>,
    /// The monitors that workspaces do not change, named as in `screens`.
    pub fixed_screens: Vec<String>,
    /// The wallpaper chosen in each theme.
    pub wallpapers: BTreeMap<String, String>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            language: "en".into(),
            keyboard: "us".into(),
            theme: "space".into(),
            boot_theme: OnBoot::Random,
            boot_wallpaper: OnBoot::Random,
            wallpaper_every: 30,
            rotation: BTreeMap::new(),
            transparency: 14,
            blur: true,
            screensaver: 5,
            lock_after: 5,
            animated_wallpaper: false,
            other_watts: 25,
            animations: Animations::Theme,
            animation_speed: 100,
            window_entrance: Entrance::Theme,
            workspace_travel: Travel::Theme,
            night_light: false,
            night_by_sun: false,
            night_warmth: 4200,
            equalizer: Equalizer::Flat,
            equalizer_bands: [0.0; equalizer::BANDS.len()],
            swap_mac_keys: false,
            invert_mouse_scroll: true,
            mouse_speed: 50,
            mouse_acceleration: true,
            left_handed: false,
            mouse_dpis: vec![400, 800, 1600, 3200],
            mice: BTreeMap::new(),
            game_mice: BTreeMap::new(),
            lights: Glow::Theme,
            lights_brightness: 100,
            lights_off_locked: true,
            lights_off_asleep: true,
            light_parts: BTreeMap::new(),
            light_sizes: BTreeMap::new(),
            gestures: BTreeMap::new(),
            shortcuts: BTreeMap::new(),
            security_updates: true,
            mail_style: true,
            update_notices: true,
            place: None,
            screens: BTreeMap::new(),
            fixed_screens: Vec::new(),
            wallpapers: BTreeMap::new(),
        }
    }
}

impl Prefs {
    /// Whether that theme can come up at random.
    pub fn rotates(&self, theme: &Theme) -> bool {
        self.rotation.get(&theme.id).copied().unwrap_or(theme.rotation)
    }

    /// The job of each swipe, in order.
    pub fn gestures(&self) -> [(&'static str, &str); GESTURES.len()] {
        GESTURES.map(|(name, usual)| (name, self.gestures.get(name).map_or(usual, String::as_str)))
    }

    fn parse(text: &str) -> Res<Self> {
        let a: Self = toml::from_str(text).map_err(|e| Failure(e.to_string()))?;
        if a.transparency > 40 {
            return Err("transparency has to be between 0 and 40.".into());
        }
        if !SCREENSAVER.contains(&a.screensaver) {
            return Err("screensaver has to be 5, 10 or 15 minutes.".into());
        }
        if !LOCK_AFTER.contains(&a.lock_after) {
            return Err("lock_after has to be 0, 5 or 10 minutes.".into());
        }
        if !WALLPAPER_EVERY.contains(&a.wallpaper_every) {
            return Err("wallpaper_every has to be 0, 15 or 30 minutes.".into());
        }
        if !(50..=200).contains(&a.animation_speed) {
            return Err("animation_speed has to be between 50 and 200.".into());
        }
        if !(2500..=6000).contains(&a.night_warmth) {
            return Err("night_warmth has to be between 2500 and 6000.".into());
        }
        if !a.equalizer_bands.iter().all(|g| (-equalizer::MOST..=equalizer::MOST).contains(g)) {
            return Err("equalizer_bands: each one goes from -12 to 12 decibels.".into());
        }
        if a.place.as_ref().is_some_and(|p| !(-90.0..=90.0).contains(&p.latitude) || !(-180.0..=180.0).contains(&p.longitude)) {
            return Err("place has a latitude or a longitude that does not exist.".into());
        }
        for (name, s) in &a.screens {
            let mode = s.mode.split_once('@').and_then(|(size, rate)| Some((size.split_once('x')?, rate)));
            let good = mode.is_some_and(|((w, h), rate)| w.parse::<u32>().is_ok() && h.parse::<u32>().is_ok() && rate.parse::<f32>().is_ok());
            if !good || !(0.5..=4.0).contains(&s.scale) {
                return Err(Failure(format!("screens: \"{name}\" needs a mode such as 1920x1080@60 and a scale from 0.5 to 4.")));
            }
        }
        if let Some((name, _)) = a.screens.iter().find(|(_, s)| s.transform > 7) {
            return Err(Failure(format!("screens: \"{name}\" has a transform that does not exist. They go from 0 to 7.")));
        }
        for s in a.screens.values().filter_map(|s| s.position.as_deref()) {
            let connector = |c: &str| !c.is_empty() && c.len() <= 40 && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
            let corner = |c: &str| c.split_once('x').is_some_and(|(x, y)| [x, y].iter().all(|n| n.parse::<i32>().is_ok_and(|n| n.abs() <= 100_000)));
            if !SIDES.contains(&s) && !corner(s) && !s.strip_prefix("mirror:").is_some_and(connector) {
                return Err(Failure(format!("screens: \"{s}\" is not a position. They are such as 1920x0, left, right, up, down and mirror:<connector>.")));
            }
        }
        if a.fixed_screens.iter().any(|k| k.trim().is_empty() || k.len() > 200) {
            return Err("fixed_screens: each one is a connector, such as DP-1, or desc: and the description of the monitor.".into());
        }
        for (name, job) in &a.gestures {
            if !GESTURES.iter().any(|(g, _)| g == name) || !GESTURE_JOBS.contains(&job.as_str()) {
                let names = GESTURES.map(|(g, _)| g).join(", ");
                return Err(Failure(format!("gestures: \"{name} = {job}\" is not right. They are {names}, and each one can do: {}.", GESTURE_JOBS.join(", "))));
            }
        }
        if a.mouse_speed > 100 {
            return Err("mouse_speed: it goes from 0 to 100.".into());
        }
        if let Some(d) = a.mouse_dpis.iter().find(|d| !mouse::DPI.contains(d)) {
            return Err(Failure(format!("mouse_dpis: {d} is not from {} to {}.", mouse::DPI.start(), mouse::DPI.end())));
        }
        if let Some((name, _)) = a.mice.iter().chain(&a.game_mice).find(|(_, m)| !mouse::DPI.contains(&m.dpi) || !mouse::RATES.contains(&m.rate)) {
            return Err(Failure(format!("mice: \"{name}\" needs a dpi from {} to {} and a rate that is one of {}.", mouse::DPI.start(), mouse::DPI.end(), mouse::RATES.map(|r| r.to_string()).join(", "))));
        }
        if a.lights_brightness > 100 {
            return Err("lights_brightness: it goes from 0 to 100.".into());
        }
        // One that no longer exists does nothing: an update may drop an action.
        if let Some((name, keys)) = a.shortcuts.iter().find(|(_, k)| !k.is_empty() && Keys::parse(k).is_none()) {
            return Err(Failure(format!("shortcuts: \"{name} = {keys}\" is not right. {}", Keys::HOW)));
        }
        // Both end up in generated files and in paths.
        let plain = |s: &str| !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_,()".contains(&b));
        if !plain(&a.language) || !plain(&a.keyboard) {
            return Err("language and keyboard are short names such as en or es.".into());
        }
        Ok(a)
    }

    pub fn load(paths: &Paths) -> Res<Self> {
        match fs::read_to_string(&paths.settings) {
            Ok(t) => Self::parse(&t).map_err(|e| Failure(format!("{}: {e}", paths.settings.display()))),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => at(&paths.settings, Err(e)),
        }
    }
}

/// Changes a single value and leaves the rest, comments included, as it was.
pub fn update(paths: &Paths, key: &[&str], new: impl Into<toml_edit::Value>) -> Res<Prefs> {
    let new = new.into();
    edit(paths, |doc| match key {
        [k] => {
            doc[*k] = value(new);
            Ok(())
        }
        [section, k] => {
            let table = doc.entry(section).or_insert(Item::Table(Table::new()));
            let table = table.as_table_like_mut().ok_or_else(|| Failure(format!("\"{section}\" has to be a section.")))?;
            table.insert(k, value(new));
            Ok(())
        }
        _ => Err("Unknown setting.".into()),
    })
}

/// Without a place there is no weather.
pub fn set_place(paths: &Paths, place: Option<&Place>) -> Res<Prefs> {
    edit(paths, |doc| {
        doc.remove("place");
        if let Some(p) = place {
            let mut t = Table::new();
            t["name"] = value(p.name.as_str());
            t["latitude"] = value(p.latitude);
            t["longitude"] = value(p.longitude);
            doc.insert("place", Item::Table(t));
        }
        Ok(())
    })
}

/// `None`: back to what the computer decides by itself.
pub fn set_screen(paths: &Paths, name: &str, screen: Option<&Screen>) -> Res<Prefs> {
    edit(paths, |doc| {
        let all = doc.entry("screens").or_insert(Item::Table(Table::new()));
        let all = all.as_table_like_mut().ok_or("\"screens\" has to be a section.")?;
        all.remove(name);
        if let Some(s) = screen {
            let mut t = toml_edit::InlineTable::new();
            t.insert("mode", s.mode.as_str().into());
            t.insert("scale", s.scale.into());
            if let Some(p) = &s.position {
                t.insert("position", p.as_str().into());
            }
            if s.transform != 0 {
                t.insert("transform", i64::from(s.transform).into());
            }
            all.insert(name, value(t));
        }
        Ok(())
    })
}

/// The one chosen, and the one made by hand.
pub fn set_equalizer(paths: &Paths, which: Equalizer, bands: &Gains) -> Res<Prefs> {
    edit(paths, |doc| {
        doc["equalizer"] = value(which.id());
        doc["equalizer_bands"] = value(bands.iter().copied().collect::<toml_edit::Value>());
        Ok(())
    })
}

/// The keys of each one, by its name. `None`: the usual ones.
pub fn set_shortcuts(paths: &Paths, changes: &[(String, Option<String>)]) -> Res<Prefs> {
    edit(paths, |doc| {
        let all = doc.entry("shortcuts").or_insert(Item::Table(Table::new()));
        let all = all.as_table_like_mut().ok_or("\"shortcuts\" has to be a section.")?;
        for (name, keys) in changes {
            match keys {
                Some(k) => drop(all.insert(name, value(k.as_str()))),
                None => drop(all.remove(name)),
            }
        }
        Ok(())
    })
}

/// `None`: back to the profile kept in the mouse or, for a game, to what there is without one.
pub fn set_mouse(paths: &Paths, model: &str, game: bool, choice: Option<Choice>) -> Res<Prefs> {
    edit(paths, |doc| {
        let all = doc.entry(if game { "game_mice" } else { "mice" }).or_insert(Item::Table(Table::new()));
        let all = all.as_table_like_mut().ok_or("\"mice\" has to be a section.")?;
        all.remove(model);
        if let Some(c) = choice {
            let mut t = toml_edit::InlineTable::new();
            t.insert("dpi", i64::from(c.dpi).into());
            t.insert("rate", i64::from(c.rate).into());
            all.insert(model, value(t));
        }
        Ok(())
    })
}

/// `None`: like the rest.
pub fn set_light_part(paths: &Paths, part: &str, glow: Option<Glow>) -> Res<Prefs> {
    edit(paths, |doc| {
        let all = doc.entry("light_parts").or_insert(Item::Table(Table::new()));
        let all = all.as_table_like_mut().ok_or("\"light_parts\" has to be a section.")?;
        match glow {
            Some(g) => drop(all.insert(part, value(g.word()))),
            None => drop(all.remove(part)),
        }
        Ok(())
    })
}

/// The DPI that are at hand in the settings.
pub fn set_dpis(paths: &Paths, all: &[u16]) -> Res<Prefs> {
    update(paths, &["mouse_dpis"], all.iter().map(|d| i64::from(*d)).collect::<toml_edit::Value>())
}

/// The monitors that workspaces do not change.
pub fn set_fixed(paths: &Paths, all: &[String]) -> Res<Prefs> {
    update(paths, &["fixed_screens"], all.iter().map(String::as_str).collect::<toml_edit::Value>())
}

fn edit(paths: &Paths, change: impl FnOnce(&mut DocumentMut) -> Res<()>) -> Res<Prefs> {
    let text = match fs::read_to_string(&paths.settings) {
        Ok(t) => t,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => return at(&paths.settings, Err(e)),
    };
    let mut doc: DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| Failure(e.to_string()))?;
    change(&mut doc)?;
    let text = doc.to_string();
    let prefs = Prefs::parse(&text)?;
    paths::write_file(&paths.settings, &text)?;
    Ok(prefs)
}

use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
};

use serde::Deserialize;

use crate::{Failure, Res, at, paths::Paths};

/// A `#rrggbb` or `#rrggbbaa` color. If it has any other shape, the theme does not load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl TryFrom<String> for Color {
    type Error = String;

    fn try_from(s: String) -> Result<Self, String> {
        let bad = || format!("\"{s}\" is not a color. It has to look like #22dcf5.");
        let hex = s.strip_prefix('#').ok_or_else(bad)?;
        if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(bad());
        }
        let n = u32::from_str_radix(hex, 16).map_err(|_| bad())?;
        let n = if hex.len() == 6 { n << 8 | 0xff } else { n };
        let [r, g, b, a] = n.to_be_bytes();
        Ok(Self { r, g, b, a })
    }
}

impl Color {
    /// `22dcf5`, without transparency.
    pub fn hex(self) -> String {
        format!("{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// `rgba(22dcf5ff)`, the way Hyprland wants it.
    pub fn hypr(self) -> String {
        format!("rgba({}{:02x})", self.hex(), self.a)
    }

    pub fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// How well one reads on the other, as WCAG counts it: from 1, nothing, to 21.
    pub fn contrast(self, other: Self) -> f32 {
        let light = |c: Self| {
            let [r, g, b] = [c.r, c.g, c.b].map(|v| {
                let v = f32::from(v) / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let (a, b) = (light(self), light(other));
        a.max(b) / a.min(b)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Corners {
    Round,
    Cut,
    Square,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Windows {
    pub corners: Corners,
    pub size: u8,
    pub border: u8,
    pub gap: u8,
    #[serde(default)]
    pub glow: u8,
    /// One or more colors; with several, the border is a gradient.
    #[serde(default)]
    pub active_border: Vec<Color>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Workspaces {
    Dots,
    Slanted,
    Numbers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Meters {
    Plain,
    Gradient,
    Blocks,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bar {
    pub workspaces: Workspaces,
    pub meters: Meters,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fonts {
    pub ui: String,
    pub mono: String,
    pub size: u8,
    /// Another one for the bar and the titles of the panels, where there is little to read.
    #[serde(default)]
    pub display: Option<Display>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Display {
    pub name: String,
    pub size: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MotionStyle {
    Smooth,
    Fast,
    Sharp,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Motion {
    pub style: MotionStyle,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Colors {
    pub bar: Color,
    pub panel: Color,
    pub window: Color,
    pub raised: Color,
    pub line: Color,
    pub edge: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub second: Color,
    pub ink: Color,
    pub alert: Color,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Terminal {
    /// The color of what is written, when it is not that of the rest of the desktop.
    #[serde(default)]
    pub foreground: Option<Color>,
    pub normal: [Color; 8],
    pub bright: [Color; 8],
}

/// The animated scene. Its code is in `scene/scene.wgsl`; here, its two pictures.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneFiles {
    pub base: String,
    pub mask: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    /// The name of the folder.
    #[serde(skip)]
    pub id: String,
    /// Where to look for its files: in the repo and in the private folder.
    #[serde(skip)]
    pub dirs: Vec<PathBuf>,
    /// The folder with its wallpapers for this person. While it is empty, the ones of
    /// the repo are used.
    #[serde(skip)]
    pub own: PathBuf,
    pub title: String,
    #[serde(default)]
    pub order: u16,
    /// Whether the random theme of each boot can be this one, unless the settings say otherwise.
    #[serde(default = "yes")]
    pub rotation: bool,
    /// Its colors come from the wallpaper. The ones written here are for when there is none.
    #[serde(default)]
    pub from_wallpaper: bool,
    #[serde(default)]
    pub logo: String,
    pub windows: Windows,
    pub bar: Bar,
    pub fonts: Fonts,
    pub motion: Motion,
    pub colors: Colors,
    pub terminal: Terminal,
    pub scene: Option<SceneFiles>,
}

fn yes() -> bool {
    true
}

/// Names end up in paths and generated files: only plain lowercase letters,
/// digits, hyphens and underscores.
pub fn valid_name(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 40
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_".contains(&b))
}

impl Theme {
    pub fn parse(text: &str) -> Res<Self> {
        let t: Self = toml::from_str(text).map_err(|e| Failure(e.to_string()))?;
        t.check()?;
        Ok(t)
    }

    fn check(&self) -> Res<()> {
        let v = &self.windows;
        let limits = [
            ("windows.size", v.size, 0, 40),
            ("windows.border", v.border, 0, 10),
            ("windows.gap", v.gap, 0, 60),
            ("windows.glow", v.glow, 0, 100),
            ("fonts.size", self.fonts.size, 10, 32),
        ];
        for (field, value, min, max) in limits {
            if !(min..=max).contains(&value) {
                return Err(Failure(format!("{field} is {value} and has to be between {min} and {max}.")));
            }
        }
        let display = self.fonts.display.as_ref();
        if let Some(size) = display.map(|f| f.size).filter(|s| !(10..=32).contains(s)) {
            return Err(Failure(format!("fonts.display.size is {size} and has to be between 10 and 32.")));
        }
        if v.active_border.len() > 4 {
            return Err("windows.active_border takes four colors at most.".into());
        }
        for text in [&self.fonts.ui, &self.fonts.mono, &self.title].into_iter().chain(display.map(|f| &f.name)) {
            if text.is_empty() || text.len() > 80 || text.chars().any(char::is_control) {
                return Err("Font names and the title cannot be empty or that long.".into());
            }
        }
        if self.logo.contains(['/', '\\']) {
            return Err("logo has to be the name of a file in the art folder.".into());
        }
        for picture in self.scene.iter().flat_map(|e| [&e.base, &e.mask]) {
            if Path::new(picture).components().any(|c| !matches!(c, Component::Normal(_))) {
                return Err(Failure(format!("scene: \"{picture}\" has to be inside the folder of the theme.")));
            }
        }
        Ok(())
    }

    pub fn active_border(&self) -> Vec<Color> {
        if self.windows.active_border.is_empty() {
            vec![self.colors.accent]
        } else {
            self.windows.active_border.clone()
        }
    }
}

/// The themes that load, in order, and the ones that do not with the reason.
pub fn all(paths: &Paths) -> Res<(Vec<Theme>, Vec<Failure>)> {
    let mut dirs: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for root in [paths.themes(), paths.private.clone()] {
        let entries = match fs::read_dir(&root) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return at(&root, Err(e)),
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() && valid_name(&name) {
                dirs.entry(name).or_default().push(path);
            }
        }
    }
    let (mut themes, mut failures) = (Vec::new(), Vec::new());
    for (id, dirs) in dirs {
        let Some(path) = dirs.iter().map(|c| c.join("theme.toml")).find(|r| r.is_file()) else {
            continue;
        };
        match at(&path, fs::read_to_string(&path)).and_then(|t| Theme::parse(&t)) {
            Ok(t) => themes.push(Theme { own: paths.wallpapers.join(&id), id, dirs, ..t }),
            Err(e) => failures.push(Failure(format!("Theme \"{id}\": {e}"))),
        }
    }
    themes.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
    Ok((themes, failures))
}

//! The monitors, as Hyprland sees them, and the light of the screen and the keyboard.

use std::process::{Command, Stdio};

use drg_core::apply::run_quiet;
use serde::Deserialize;

use crate::latest::Latest;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Monitor {
    /// `eDP-1`, `DP-1`...
    pub name: String,
    #[serde(default)]
    pub make: String,
    #[serde(default)]
    pub model: String,
    /// `Dell Inc. DELL U2720Q 8Y8P413`
    #[serde(default)]
    pub description: String,
    /// Its corner among the others, over the scale.
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(rename = "refreshRate")]
    pub rate: f32,
    pub scale: f64,
    /// How it is turned, as in the settings.
    #[serde(default)]
    pub transform: u8,
    /// `2560x1440@143.86Hz`
    #[serde(default, rename = "availableModes")]
    modes: Vec<String>,
    #[serde(default)]
    disabled: bool,
    /// The number of the one it copies, or `none`.
    #[serde(default, rename = "mirrorOf")]
    mirror_of: String,
}

impl Monitor {
    /// That of the computer itself, which does not move.
    pub fn is_built_in(&self) -> bool {
        ["eDP", "LVDS", "DSI"].iter().any(|k| self.name.starts_with(k))
    }

    /// It shows the same as another one.
    pub fn is_mirror(&self) -> bool {
        !matches!(self.mirror_of.as_str(), "" | "none")
    }

    /// How it is called in the settings: by what it is and not by where it is plugged in,
    /// unless it does not say or there is another one just like it.
    pub fn key(&self, all: &[Self]) -> String {
        // A comma or a quote would mean something else to Hyprland.
        let odd = self.description.is_empty() || self.description.contains([',', '"', '\\', '#']);
        let twins = all.iter().filter(|m| m.description == self.description).count() > 1;
        if self.is_built_in() || odd || twins { self.name.clone() } else { format!("desc:{}", self.description) }
    }

    /// The sizes it admits, the biggest first.
    pub fn sizes(&self) -> Vec<(u32, u32)> {
        let mut all: Vec<(u32, u32)> = self.modes.iter().filter_map(|m| Some(parse_mode(m)?.0)).chain([(self.width, self.height)]).collect();
        all.sort_unstable_by_key(|(w, h)| std::cmp::Reverse((w * h, *w)));
        all.dedup();
        all
    }

    /// How often it can be drawn at that size, in hertz, the fastest first.
    pub fn rates(&self, size: (u32, u32)) -> Vec<f32> {
        let mut all: Vec<f32> = self.modes.iter().filter_map(|m| parse_mode(m)).filter(|(s, _)| *s == size).map(|(_, r)| r).collect();
        if all.is_empty() {
            all.push(self.rate);
        }
        all.sort_unstable_by(|a, b| b.total_cmp(a));
        // Many monitors list the same one twice.
        all.dedup_by(|a, b| (*a - *b).abs() < 0.02);
        all
    }
}

fn parse_mode(m: &str) -> Option<((u32, u32), f32)> {
    let (size, rate) = m.trim_end_matches("Hz").split_once('@')?;
    let (w, h) = size.split_once('x')?;
    Some(((w.parse().ok()?, h.parse().ok()?), rate.parse().ok()?))
}

/// The scales at which that size stays sharp: Hyprland turns down those that leave a
/// fraction of a pixel. They go by 120ths, as Wayland counts them.
pub fn scales((w, h): (u32, u32)) -> Vec<f64> {
    (120..=360).filter(|k| (w * 120).is_multiple_of(*k) && (h * 120).is_multiple_of(*k) && h * 120 / k >= 600).map(|k| f64::from(k) / 120.0).collect()
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let r = Command::new(program).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    r.status.success().then(|| String::from_utf8_lossy(&r.stdout).into_owned())
}

pub fn monitors() -> Vec<Monitor> {
    // With "all", also those that show the same as another one.
    let mut all: Vec<Monitor> = output("hyprctl", &["-j", "monitors", "all"]).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    all.retain(|m| !m.disabled || m.is_mirror());
    // The rest are placed around the first one.
    all.sort_by_key(|m| !m.is_built_in());
    all
}

/// The fixed ones after changing one of them. There is always another whose workspaces
/// change: with the last one, the rest of those plugged in stop being fixed.
pub fn fix(all: &[Monitor], before: &[String], name: &str, on: bool) -> Vec<String> {
    let is = |m: &Monitor, k: &String| *k == m.name || *k == m.key(all);
    let Some(this) = all.iter().find(|m| m.name == name) else { return before.to_vec() };
    let mut after: Vec<String> = before.iter().filter(|k| !is(this, k)).cloned().collect();
    if on {
        let another = all.iter().any(|m| m.name != name && !m.is_mirror() && !after.iter().any(|k| is(m, k)));
        if !another {
            after.retain(|k| !all.iter().any(|m| is(m, k)));
        }
        after.push(this.key(all));
    }
    after
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Light {
    Screen,
    Keyboard,
}

impl Light {
    fn of(self) -> [&'static str; 2] {
        match self {
            Self::Screen => ["-c", "backlight"],
            Self::Keyboard => ["-d", "*kbd_backlight"],
        }
    }
}

/// From 0 to 1. `None`: this computer cannot change it.
pub fn light(which: Light) -> Option<f32> {
    let [how, what] = which.of();
    parse_light(&output("brightnessctl", &["-m", how, what])?)
}

fn parse_light(line: &str) -> Option<f32> {
    Some(line.lines().next()?.split(',').nth(3)?.strip_suffix('%')?.parse::<f32>().ok()? / 100.0)
}

pub fn set_light(which: Light, fraction: f32) {
    static SCREEN: Latest<f32> = Latest::new();
    static KEYBOARD: Latest<f32> = Latest::new();
    fn set(which: Light, fraction: f32) {
        let [how, what] = which.of();
        // The screen never goes off completely.
        let least = if which == Light::Screen { "-n5" } else { "-n0" };
        run_quiet("brightnessctl", &["-q", how, what, least, "set", &format!("{:.0}%", fraction * 100.0)]);
    }
    match which {
        Light::Screen => SCREEN.run(fraction, |f| set(Light::Screen, f)),
        Light::Keyboard => KEYBOARD.run(fraction, |f| set(Light::Keyboard, f)),
    }
}

#[cfg(test)]
mod tests {
    use super::{Monitor, fix, parse_light, scales};

    #[test]
    fn modes_of_a_monitor() {
        let json = r#"[{"id":0,"name":"DP-1","make":"Dell","model":"X","width":2560,"height":1440,"refreshRate":143.85600,"scale":1.00,"availableModes":["2560x1440@59.95Hz","2560x1440@143.86Hz","2560x1440@143.86Hz","1920x1080@60.00Hz"]}]"#;
        let m: Vec<Monitor> = serde_json::from_str(json).unwrap();
        assert_eq!(m[0].sizes(), [(2560, 1440), (1920, 1080)]);
        assert_eq!(m[0].rates((2560, 1440)), [143.86, 59.95]);
        assert_eq!(m[0].rates((800, 600)), [143.856]);
    }

    #[test]
    fn known_by_what_they_are() {
        let m = |name: &str, about: &str| -> Monitor { serde_json::from_str(&format!(r#"{{"name":"{name}","description":"{about}","width":1,"height":1,"refreshRate":60,"scale":1}}"#)).unwrap() };
        let all = [m("eDP-1", "Apple"), m("DP-1", "Dell U2720Q 1"), m("DP-2", "LG"), m("DP-3", "LG"), m("DP-4", ""), m("DP-5", "Acer, Inc.")];
        assert_eq!(all.iter().map(|m| m.key(&all)).collect::<Vec<_>>(), ["eDP-1", "desc:Dell U2720Q 1", "DP-2", "DP-3", "DP-4", "DP-5"]);
    }

    #[test]
    fn one_monitor_always_changes() {
        let m = |name: &str, about: &str| -> Monitor { serde_json::from_str(&format!(r#"{{"name":"{name}","description":"{about}","width":1,"height":1,"refreshRate":60,"scale":1}}"#)).unwrap() };
        let all = [m("DP-1", "Asus"), m("DP-2", "Dell")];
        let far = "desc:Far away".to_owned();
        let one = fix(&all, std::slice::from_ref(&far), "DP-2", true);
        assert_eq!(one, [far.as_str(), "desc:Dell"]);
        assert_eq!(fix(&all, &one, "DP-1", true), [far.as_str(), "desc:Asus"]);
        assert_eq!(fix(&all, &one, "DP-2", false), [far.as_str()]);
        // From when it was saved by its connector.
        assert!(fix(&all, &["DP-2".into()], "DP-2", false).is_empty());
    }

    #[test]
    fn sharp_scales() {
        let mac = scales((2880, 1800));
        assert!(mac.contains(&1.0) && mac.contains(&1.5) && mac.contains(&2.0) && !mac.contains(&1.75), "{mac:?}");
        assert_eq!(parse_light("intel_backlight,backlight,512,50%,1024\n"), Some(0.5));
        assert_eq!(parse_light(""), None);
    }
}

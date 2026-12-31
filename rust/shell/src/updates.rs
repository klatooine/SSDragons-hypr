//! What drg-updates.service leaves written each day: system/updates.sh.

use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use drg_core::{Failure, Res};
use iced::futures::Stream;
use serde::Deserialize;

use crate::feeds::worker;

const STATE: &str = "/var/lib/drg/updates.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Updates {
    /// Seconds since 1970. 0: never.
    pub checked: i64,
    /// Why it could not look, if it could not.
    pub error: String,
    /// Why the security ones are still waiting: "battery", "system" or what pacman said.
    pub held: String,
    /// There is a newer kernel than the one running.
    pub reboot: bool,
    /// The list of security problems did not answer, so nobody looked for critical ones.
    pub blind: bool,
    pub pending: Vec<Pending>,
    /// The last ones it installed on its own, and when.
    pub installed: Vec<Installed>,
    pub installed_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Pending {
    pub name: String,
    pub old: String,
    pub new: String,
    pub aur: bool,
    /// "Critical", "High" or nothing.
    pub severity: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Installed {
    pub name: String,
    pub new: String,
}

pub fn watch() -> impl Stream<Item = Updates> {
    worker("updates", |emit| {
        let mut before = None;
        loop {
            let when = fs::metadata(STATE).and_then(|m| m.modified()).ok();
            if when.is_some() && when != before {
                before = when;
                if let Some(u) = read(Path::new(STATE)) && !emit(u) {
                    return;
                }
            }
            thread::sleep(Duration::from_secs(5));
        }
    })
}

fn read(file: &Path) -> Option<Updates> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

/// Looks again now. It comes back when it is done.
pub fn check() -> Res<()> {
    let r = Command::new("systemctl").args(["start", "drg-updates.service"]).stdin(Stdio::null()).output().map_err(|e| Failure(e.to_string()))?;
    if r.status.success() { Ok(()) } else { Err(Failure(String::from_utf8_lossy(&r.stderr).lines().next().unwrap_or("systemctl").to_owned())) }
}

/// What has been told already: the day of the last notice, the last security ones
/// installed, and the last reason why they were held.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Told {
    pub day: String,
    pub installed_at: i64,
    pub held: String,
    pub blind: bool,
}

impl Told {
    pub fn load(file: &Path) -> Self {
        let text = fs::read_to_string(file).unwrap_or_default();
        let mut l = text.lines().map(str::to_owned);
        Self { day: l.next().unwrap_or_default(), installed_at: l.next().and_then(|n| n.parse().ok()).unwrap_or(0), held: l.next().unwrap_or_default(), blind: l.next().is_some_and(|b| b == "blind") }
    }

    pub fn save(&self, file: &Path) {
        let _ = drg_core::paths::write_file(file, &format!("{}\n{}\n{}\n{}\n", self.day, self.installed_at, self.held, if self.blind { "blind" } else { "" }));
    }
}

/// What deserves a notice now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct News {
    pub installed: bool,
    pub held: bool,
    pub blind: bool,
    pub pending: bool,
}

/// Once a day at most for what is pending; the security ones, each time they are news.
pub fn news(u: &Updates, told: &mut Told, today: &str, wanted: bool) -> News {
    let r = News {
        installed: u.installed_at > told.installed_at,
        held: !u.held.is_empty() && u.held != told.held,
        blind: u.blind && !told.blind,
        pending: wanted && !u.pending.is_empty() && told.day != today,
    };
    told.installed_at = u.installed_at;
    told.held.clone_from(&u.held);
    told.blind = u.blind;
    if r.pending {
        told.day = today.to_owned();
    }
    r
}

#[cfg(test)]
mod tests {
    use super::{News, Pending, Told, Updates, news};

    #[test]
    fn once_a_day() {
        let u: Updates = serde_json::from_str(r#"{"checked":10,"error":"","held":"","reboot":false,"pending":[{"name":"vim","old":"1","new":"2","aur":false,"severity":""}],"installed":[],"installed_at":0}"#).unwrap();
        let mut told = Told::default();
        let pending = News { pending: true, ..News::default() };
        assert_eq!(news(&u, &mut told, "2026-12-26", true), pending);
        assert_eq!(news(&u, &mut told, "2026-12-26", true), News::default());
        assert_eq!(news(&u, &mut told, "2026-12-27", false), News::default());
        assert_eq!(news(&u, &mut told, "2026-12-27", true), pending);
        let safe = Updates { installed_at: 11, held: "battery".into(), pending: vec![Pending::default()], ..u };
        assert_eq!(news(&safe, &mut told, "2026-12-27", true), News { installed: true, held: true, ..News::default() });
        assert_eq!(news(&safe, &mut told, "2026-12-27", true), News::default());
        // When the security list stops answering, once and not every day.
        let blind = Updates { blind: true, ..safe.clone() };
        assert_eq!(news(&blind, &mut told, "2026-12-27", true), News { blind: true, ..News::default() });
        assert_eq!(news(&blind, &mut told, "2026-12-27", true), News::default());
        let file = std::env::temp_dir().join(format!("drg-told-{}", std::process::id()));
        told.save(&file);
        assert_eq!(Told::load(&file), told);
        let _ = std::fs::remove_file(&file);
        assert!(!news(&safe, &mut told, "2026-12-27", true).blind && news(&blind, &mut told, "2026-12-27", true).blind);
    }
}

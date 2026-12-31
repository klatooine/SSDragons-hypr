//! What is kept from one session to the next: the notifications of the last days and
//! until when not to disturb.

use std::{os::unix::fs::PermissionsExt, path::PathBuf};

use drg_core::paths::{self, Paths};
use jiff::{Timestamp, Zoned, civil};
use serde::{Deserialize, Serialize};
use shell::{latest::Latest, notices::Notice};

use crate::{Kept, MAX_KEPT, Shell};

const DAYS: i64 = 7;
/// Theirs start here: programs count from 1, and ours are much higher.
const FIRST: u32 = 1 << 31;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Old {
    app: String,
    title: String,
    body: String,
    urgent: bool,
    at: i64,
}

fn file(paths: &Paths) -> PathBuf {
    paths.state.join("notices.json")
}

fn recent(all: Vec<Old>, now: i64) -> impl Iterator<Item = Old> {
    all.into_iter().filter(move |o| now - o.at < DAYS * 24 * 3600).take(MAX_KEPT)
}

pub fn load(paths: &Paths) -> Vec<Kept> {
    let text = std::fs::read_to_string(file(paths)).unwrap_or_default();
    let all: Vec<Old> = serde_json::from_str(&text).unwrap_or_default();
    let now = Zoned::now();
    let back = |(id, o): (u32, Old)| {
        let arrived_at = Timestamp::from_second(o.at).ok()?.to_zoned(now.time_zone().clone());
        // The program that sent it no longer waits for an answer.
        let notice = Notice { id, app: o.app, title: o.title, body: o.body, urgente: o.urgent, lasts: None, answers: false, fraction: None };
        Some(Kept { notice, arrived_at, until: None, new: false })
    };
    (FIRST..).zip(recent(all, now.timestamp().as_second())).filter_map(back).collect()
}

/// Writes them if they changed. Volume bars and the like are not worth keeping.
pub fn save(i: &mut Shell) {
    static WRITE: Latest<(PathBuf, Vec<Old>)> = Latest::new();
    let old = |k: &Kept| Old { app: k.notice.app.clone(), title: k.notice.title.clone(), body: k.notice.body.clone(), urgent: k.notice.urgente, at: k.arrived_at.timestamp().as_second() };
    let all: Vec<Old> = i.notices.iter().filter(|k| k.notice.fraction.is_none()).map(old).collect();
    if all == i.written {
        return;
    }
    i.written.clone_from(&all);
    WRITE.run((file(&i.paths), all), |(file, all)| {
        let Ok(text) = serde_json::to_string(&all) else { return };
        // Messages are nobody else's business.
        let done = paths::write_file(&file, &text).and_then(|()| drg_core::at(&file, std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))));
        if let Err(e) = done {
            eprintln!("{e}");
        }
    });
}

/// Do not disturb: how long for, and the second when it ends.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Quiet {
    #[default]
    Off,
    Hour(i64),
    Morning(i64),
    Always,
}

impl Quiet {
    pub fn hour(now: &Zoned) -> Self {
        Self::Hour(now.timestamp().as_second() + 3600)
    }

    /// Until the next eight in the morning.
    pub fn morning(now: &Zoned) -> Self {
        let eight = civil::time(8, 0, 0, 0);
        let day = if now.time() < eight { Some(now.date()) } else { now.date().tomorrow().ok() };
        let at = day.and_then(|d| d.to_datetime(eight).to_zoned(now.time_zone().clone()).ok());
        at.map_or(Self::Always, |z| Self::Morning(z.timestamp().as_second()))
    }

    pub fn is_on(self) -> bool {
        self != Self::Off
    }

    pub fn until(self) -> Option<i64> {
        match self {
            Self::Hour(s) | Self::Morning(s) => Some(s),
            Self::Off | Self::Always => None,
        }
    }

    /// The same one, or none if its time has passed.
    pub fn at(self, now: i64) -> Self {
        if self.until().is_some_and(|s| s <= now) { Self::Off } else { self }
    }

    fn parse(text: &str) -> Self {
        let mut parts = text.split_whitespace();
        let (what, until) = (parts.next(), parts.next().and_then(|s| s.parse().ok()));
        match (what, until) {
            (Some("hour"), Some(s)) => Self::Hour(s),
            (Some("morning"), Some(s)) => Self::Morning(s),
            (Some("always"), _) => Self::Always,
            _ => Self::Off,
        }
    }

    pub fn load(paths: &Paths) -> Self {
        Self::parse(&std::fs::read_to_string(paths.state.join("quiet")).unwrap_or_default()).at(Timestamp::now().as_second())
    }

    pub fn save(self, paths: &Paths) {
        let text = match self {
            Self::Off => "off".to_owned(),
            Self::Hour(s) => format!("hour {s}"),
            Self::Morning(s) => format!("morning {s}"),
            Self::Always => "always".to_owned(),
        };
        if let Err(e) = paths::write_file(&paths.state.join("quiet"), &text) {
            eprintln!("{e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Old, Quiet, recent};

    #[test]
    fn quiet_until_the_morning() {
        let at = |t: &str| t.parse::<jiff::Zoned>().unwrap();
        let eight = at("2026-12-28T08:00[Europe/Madrid]").timestamp().as_second();
        assert_eq!(Quiet::morning(&at("2026-12-27T23:30[Europe/Madrid]")), Quiet::Morning(eight));
        assert_eq!(Quiet::morning(&at("2026-12-28T02:00[Europe/Madrid]")), Quiet::Morning(eight));
        assert_eq!((Quiet::Morning(eight).at(eight - 1), Quiet::Morning(eight).at(eight)), (Quiet::Morning(eight), Quiet::Off));
        assert_eq!((Quiet::parse("hour 12\n"), Quiet::parse("always"), Quiet::parse("nonsense 3")), (Quiet::Hour(12), Quiet::Always, Quiet::Off));
    }

    #[test]
    fn a_week_is_enough() {
        let old = |at| Old { app: String::new(), title: String::new(), body: String::new(), urgent: false, at };
        let day = 24 * 3600;
        assert_eq!(recent(vec![old(9 * day), old(3 * day), old(day)], 10 * day - 1).map(|o| o.at).collect::<Vec<_>>(), [9 * day, 3 * day]);
    }
}

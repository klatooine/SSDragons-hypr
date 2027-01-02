//! Figures and dates, as people write them.

use docker::world::{Port, State};
use drg_core::i18n::{self, t, tf};
use jiff::Timestamp;

/// In powers of ten, as Docker itself counts them.
pub fn size(n: u64) -> String {
    #[expect(clippy::cast_precision_loss, reason = "one decimal is enough")]
    let n = n as f64;
    let (v, unit) = match n {
        n if n < 1e6 => (n / 1e3, "kB"),
        n if n < 1e9 => (n / 1e6, "MB"),
        n => (n / 1e9, "GB"),
    };
    let text = if v >= 100.0 || unit == "kB" { format!("{v:.0}") } else { format!("{v:.1}") };
    format!("{} {unit}", local(text))
}

pub fn percent(v: f32) -> String {
    format!("{} %", local(if v >= 99.95 { format!("{v:.0}") } else { format!("{v:.1}") }))
}

fn local(text: String) -> String {
    if i18n::decimal_comma() { text.replace('.', ",") } else { text }
}

/// The date of a file of JSON, in seconds. 0: it says none.
pub fn seconds(date: &str) -> i64 {
    date.parse::<Timestamp>().map_or(0, Timestamp::as_second)
}

/// How long it has been since then, in the biggest unit that says something.
pub fn since(then: i64, now: i64) -> String {
    let s = now.saturating_sub(then).max(0);
    let (n, one, many) = match s {
        0..60 => return t("a moment").to_owned(),
        60..3600 => (s / 60, t("1 minute"), "{} minutes"),
        3600..86_400 => (s / 3600, t("1 hour"), "{} hours"),
        86_400..5_184_000 => (s / 86_400, t("1 day"), "{} days"),
        5_184_000..63_072_000 => (s / 2_592_000, "", "{} months"),
        _ => (s / 31_536_000, "", "{} years"),
    };
    if n == 1 {
        return one.to_owned();
    }
    match many {
        "{} minutes" => tf("{} minutes", &[&n]),
        "{} hours" => tf("{} hours", &[&n]),
        "{} days" => tf("{} days", &[&n]),
        "{} months" => tf("{} months", &[&n]),
        _ => tf("{} years", &[&n]),
    }
}

pub fn ago(then: i64) -> String {
    tf("{} ago", &[&since(then, Timestamp::now().as_second())])
}

pub fn state(s: State) -> String {
    match s {
        State::Running => t("Running").to_owned(),
        State::Unhealthy => t("Fails its own check").to_owned(),
        State::Restarting => t("Restarting over and over").to_owned(),
        State::Paused => t("Paused").to_owned(),
        State::Created => t("Never started").to_owned(),
        s @ State::Ended(n) if s.failed() => tf("Ended with error {}", &[&n]),
        State::Ended(_) => t("Stopped").to_owned(),
    }
}

/// `8080 → 80`, or `5432` if only the other containers reach it.
pub fn port(p: &Port) -> String {
    let inside = if p.kind == "tcp" { p.inside.to_string() } else { format!("{}/{}", p.inside, p.kind) };
    p.outside.map_or(inside.clone(), |o| format!("{o} → {inside}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_and_clear() {
        assert_eq!([0, 24_484_486, 452_446_344, 12_300_000_000].map(size), ["0 kB", "24.5 MB", "452 MB", "12.3 GB"]);
        assert_eq!([5, 60, 7200, 86_400 * 3, 86_400 * 70, 86_400 * 800].map(|s| since(0, s)), ["a moment", "1 minute", "2 hours", "3 days", "2 months", "2 years"]);
        assert_eq!(port(&Port { outside: Some(8080), inside: 80, kind: "tcp".into() }), "8080 → 80");
        assert_eq!(seconds("2027-01-02T08:32:37.5Z"), 1_798_878_757);
    }
}

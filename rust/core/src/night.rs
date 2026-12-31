//! The night light: always, never or following the sun, and as warm as one likes.

use std::fs;

use jiff::Zoned;

use crate::{
    Res,
    apply::run_quiet,
    paths::{self, Paths},
    settings::Prefs,
    sun,
};

/// The light of the day, in kelvin: nothing changes.
const DAY: u16 = 6500;
const STEP: i64 = 600;

/// From 0 to 1, by the sun of the city of the weather or, without a city, by the clock.
fn by_sun(prefs: &Prefs, second: i64) -> f64 {
    match &prefs.place {
        Some(p) => sun::warmth(second, p.latitude, p.longitude),
        None => {
            let hour = jiff::Timestamp::from_second(second).map_or(12, |t| t.to_zoned(jiff::tz::TimeZone::system()).hour());
            if (7..20).contains(&hour) { 0.0 } else { 1.0 }
        }
    }
}

/// What was asked for by hand while it follows the sun: it lasts until the sun would change it.
fn by_hand(paths: &Paths, now: i64) -> Option<bool> {
    let text = fs::read_to_string(paths.state.join("night")).ok()?;
    let (on, until) = text.trim().split_once(' ')?;
    (until.parse::<i64>().ok()? > now).then_some(on == "on")
}

/// How warm it has to be right now, in kelvin. `None`: as by day.
pub fn now(paths: &Paths, prefs: &Prefs) -> Option<u16> {
    let second = Zoned::now().timestamp().as_second();
    let much = if prefs.night_by_sun {
        by_hand(paths, second).map_or_else(|| by_sun(prefs, second), |on| f64::from(u8::from(on)))
    } else {
        f64::from(u8::from(prefs.night_light))
    };
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "it stays between two u16")]
    // By fifties: the eye does not see less, and it is not told every minute.
    let kelvin = ((f64::from(DAY) - much * f64::from(DAY - prefs.night_warmth)) / 50.0).round() as u16 * 50;
    (kelvin < DAY).then_some(kelvin)
}

/// Turns it on or off by hand. Following the sun, only until the next dawn or dusk.
pub fn toggle(paths: &Paths, prefs: &Prefs) -> Res<bool> {
    let on = now(paths, prefs).is_none();
    let second = Zoned::now().timestamp().as_second();
    let dark = |s: i64| by_sun(prefs, s) > 0.5;
    let until = (1..=144).map(|n| second + n * STEP).find(|s| dark(*s) != dark(second)).unwrap_or(second + 144 * STEP);
    paths::write_file(&paths.state.join("night"), &format!("{} {until}\n", if on { "on" } else { "off" }))?;
    Ok(on)
}

/// A new choice in the settings counts from now on.
pub fn forget(paths: &Paths) {
    let _ = fs::remove_file(paths.state.join("night"));
}

pub fn put(kelvin: Option<u16>) {
    let running = std::process::Command::new("pidof").args(["-q", "hyprsunset"]).status().is_ok_and(|s| s.success());
    match (kelvin, running) {
        // By systemd, so that it outlives whoever asked for it.
        (Some(k), false) => run_quiet("systemd-run", &["--user", "--quiet", "--collect", "hyprsunset", "--temperature", &k.to_string()]),
        (Some(k), true) => run_quiet("hyprctl", &["hyprsunset", "temperature", &k.to_string()]),
        (None, true) => run_quiet("pkill", &["-x", "hyprsunset"]),
        (None, false) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::{by_hand, now, toggle};
    use crate::{paths::Paths, settings::Prefs};

    #[test]
    fn by_hand_until_the_sun_changes_it() {
        let d = tempfile::tempdir().unwrap();
        let paths = Paths { state: d.path().into(), ..Paths::from_env().unwrap() };
        let fixed = |night_light| Prefs { night_light, night_warmth: 4000, ..Prefs::default() };
        assert_eq!((now(&paths, &fixed(true)), now(&paths, &fixed(false))), (Some(4000), None));
        let prefs = Prefs { night_by_sun: true, ..Prefs::default() };
        let before = now(&paths, &prefs).is_some();
        assert_eq!(toggle(&paths, &prefs).unwrap(), !before);
        assert_eq!(now(&paths, &prefs).is_some(), !before);
        let second = jiff::Timestamp::now().as_second();
        assert_eq!(by_hand(&paths, second + 86_400), None);
    }
}

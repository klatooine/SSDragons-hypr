//! Where the sun is, to know when the light has to be warmer.

use std::f64::consts::TAU;

/// Height of the sun over the horizon, in degrees, at that Unix time. Good to a tenth or
/// two of a degree, which is less than a minute of sunset.
pub fn height(second: i64, latitude: f64, longitude: f64) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "an f64 holds the seconds of millions of years")]
    let days = second as f64 / 86_400.0 - 10_957.5; // since noon of 2000-01-01
    let turn = |degrees: f64| degrees.rem_euclid(360.0).to_radians();
    let anomaly = turn(357.529 + 0.985_600_28 * days);
    let along = turn(280.459 + 0.985_647_36 * days + 1.915 * anomaly.sin() + 0.020 * (2.0 * anomaly).sin());
    let tilt = (23.439 - 0.000_000_36 * days).to_radians();
    let declination = (tilt.sin() * along.sin()).asin();
    let ascension = (tilt.cos() * along.sin()).atan2(along.cos());
    let sidereal = (18.697_374_558 + 24.065_709_824_419_08 * days).rem_euclid(24.0) / 24.0 * TAU;
    let hour = sidereal + longitude.to_radians() - ascension;
    let latitude = latitude.to_radians();
    (latitude.sin() * declination.sin() + latitude.cos() * declination.cos() * hour.cos()).asin().to_degrees()
}

/// How warm the light should be: 0 by day, 1 at night, and little by little between them.
pub fn warmth(second: i64, latitude: f64, longitude: f64) -> f64 {
    ((3.0 - height(second, latitude, longitude)) / 8.0).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::{height, warmth};

    #[test]
    fn the_sun_of_madrid() {
        let (latitude, longitude) = (40.42, -3.70);
        // 27 December 2026: it sets at 17:55 and rises at 8:37, local time.
        let midnight = 1_798_329_600; // 2026-12-27 00:00 UTC
        let at = |hour: i64, minute: i64| height(midnight + hour * 3600 + minute * 60, latitude, longitude);
        // It is seen to set when its center is 0.83 degrees below.
        assert!((at(16, 55) + 0.83).abs() < 0.5, "{}", at(16, 55));
        assert!((at(7, 37) + 0.83).abs() < 0.5, "{}", at(7, 37));
        assert!((at(12, 16) - 26.3).abs() < 0.5, "{}", at(12, 16));
        // And in summer, at noon, very high.
        assert!(height(1_782_000_000 + 12 * 3600 + 17 * 60, latitude, longitude) > 72.0);
    }

    #[test]
    fn little_by_little() {
        let at = |hour: f64| warmth(1_798_329_600 + (hour * 3600.0) as i64, 40.42, -3.70);
        assert_eq!((at(12.0), at(22.0)), (0.0, 1.0));
        let dusk = at(17.0);
        assert!(dusk > 0.2 && dusk < 0.8, "{dusk}");
    }
}

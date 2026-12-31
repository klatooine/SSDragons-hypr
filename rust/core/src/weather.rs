//! The weather, from Open-Meteo: free, without an account and without a key. It only
//! ever hears the coordinates of the city.

use std::{
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};

use serde::Deserialize;
use serde_json::Value;

use crate::{
    Failure, Res,
    i18n::{self, t},
    paths::{Paths, write_file},
    settings::Place,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sky {
    Clear,
    Cloudy,
    Overcast,
    Fog,
    Rain,
    Snow,
    Storm,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Weather {
    pub temp: f32,
    pub feels: f32,
    pub humidity: f32,
    /// km/h
    pub wind: f32,
    pub sky: Sky,
    pub day: bool,
    /// From the current one on.
    pub hours: Vec<Hour>,
    pub days: Vec<Day>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hour {
    /// `18:00`
    pub time: String,
    pub temp: f32,
    pub sky: Sky,
    pub day: bool,
    /// Chance of rain, from 0 to 100.
    pub rain: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    /// `2026-12-26`
    pub date: String,
    pub sky: Sky,
    pub min: f32,
    pub max: f32,
    pub rain: f32,
    pub sunrise: String,
    pub sunset: String,
}

/// The codes of the World Meteorological Organization.
fn sky(code: i64) -> Sky {
    match code {
        0 | 1 => Sky::Clear,
        2 => Sky::Cloudy,
        45 | 48 => Sky::Fog,
        51..=67 | 80..=82 => Sky::Rain,
        71..=77 | 85 | 86 => Sky::Snow,
        95..=99 => Sky::Storm,
        _ => Sky::Overcast,
    }
}

impl Sky {
    pub fn name(self) -> &'static str {
        match self {
            Self::Clear => t("Clear sky"),
            Self::Cloudy => t("Some clouds"),
            Self::Overcast => t("Overcast"),
            Self::Fog => t("Fog"),
            Self::Rain => t("Rain"),
            Self::Snow => t("Snow"),
            Self::Storm => t("Storm"),
        }
    }
}

fn ask(url: &str, fields: &[(&str, String)]) -> Res<String> {
    let mut c = Command::new("curl");
    c.args(["--silent", "--show-error", "--fail", "--max-time", "15", "--max-filesize", "1000000", "--proto", "=https", "--get", url]).stdin(Stdio::null());
    for (name, value) in fields {
        c.arg("--data-urlencode").arg(format!("{name}={value}"));
    }
    let r = c.output().map_err(|e| Failure(format!("Cannot open curl: {e}")))?;
    if !r.status.success() {
        return Err(Failure(String::from_utf8_lossy(&r.stderr).trim().to_owned()));
    }
    String::from_utf8(r.stdout).map_err(|_| "The answer is not text.".into())
}

fn parse(json: &str) -> Option<Weather> {
    let v: Value = serde_json::from_str(json).ok()?;
    let number = |v: &Value| v.as_f64().map(|n| n as f32);
    let now = v.get("current")?;
    let get = |k: &str| number(now.get(k)?);
    let list = |part: &str, k: &str| v.get(part).and_then(|p| p.get(k)).and_then(Value::as_array).cloned().unwrap_or_default();
    let at = |l: &[Value], i: usize| l.get(i).and_then(number);
    let text = |l: &[Value], i: usize| l.get(i).and_then(Value::as_str).unwrap_or_default().to_owned();
    let clock = |s: String| s.split_once('T').map(|(_, h)| h.to_owned()).unwrap_or_default();
    let code = |l: &[Value], i: usize| sky(l.get(i).and_then(Value::as_i64).unwrap_or(3));

    let (times, temps, codes, lights, rains) = (list("hourly", "time"), list("hourly", "temperature_2m"), list("hourly", "weather_code"), list("hourly", "is_day"), list("hourly", "precipitation_probability"));
    // "2026-12-26T18:15" is after "2026-12-26T18:00": the hour going on counts too.
    let this_hour = now.get("time").and_then(Value::as_str)?.get(..13)?;
    let from = times.iter().position(|t| t.as_str().is_some_and(|t| t.starts_with(this_hour))).unwrap_or(0);
    let hours = (from..times.len().min(from + 24)).filter_map(|i| Some(Hour { time: clock(text(&times, i)), temp: at(&temps, i)?, sky: code(&codes, i), day: at(&lights, i) != Some(0.0), rain: at(&rains, i).unwrap_or(0.0) })).collect();

    let (dates, codes, min, max) = (list("daily", "time"), list("daily", "weather_code"), list("daily", "temperature_2m_min"), list("daily", "temperature_2m_max"));
    let (rain, up, down) = (list("daily", "precipitation_probability_max"), list("daily", "sunrise"), list("daily", "sunset"));
    let days = (0..dates.len()).filter_map(|i| Some(Day { date: text(&dates, i), sky: code(&codes, i), min: at(&min, i)?, max: at(&max, i)?, rain: at(&rain, i).unwrap_or(0.0), sunrise: clock(text(&up, i)), sunset: clock(text(&down, i)) })).collect();
    Some(Weather {
        temp: get("temperature_2m")?,
        feels: get("apparent_temperature")?,
        humidity: get("relative_humidity_2m").unwrap_or(0.0),
        wind: get("wind_speed_10m").unwrap_or(0.0),
        sky: sky(now.get("weather_code")?.as_i64()?),
        day: get("is_day") != Some(0.0),
        hours,
        days,
    })
}

/// The last one saved, if it is of that place and less than three hours old.
pub fn saved(paths: &Paths, place: &Place) -> Option<Weather> {
    let file = paths.state.join("weather.json");
    let age = SystemTime::now().duration_since(std::fs::metadata(&file).ok()?.modified().ok()?).unwrap_or_default();
    let text = std::fs::read_to_string(&file).ok()?;
    let (whose, json) = text.split_once('\n')?;
    (age < Duration::from_secs(3 * 3600) && whose == mark(place)).then(|| parse(json)).flatten()
}

fn mark(p: &Place) -> String {
    format!("{} {}", p.latitude, p.longitude)
}

pub fn fetch(paths: &Paths, place: &Place) -> Res<Weather> {
    let words = |s: &str| s.to_owned();
    let json = ask(
        "https://api.open-meteo.com/v1/forecast",
        &[
            ("latitude", place.latitude.to_string()),
            ("longitude", place.longitude.to_string()),
            ("current", words("temperature_2m,apparent_temperature,relative_humidity_2m,is_day,weather_code,wind_speed_10m")),
            ("hourly", words("temperature_2m,precipitation_probability,weather_code,is_day")),
            ("daily", words("weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset")),
            ("timezone", words("auto")),
            ("forecast_days", words("7")),
        ],
    )?;
    let w = parse(&json).ok_or("Open-Meteo answered something else.")?;
    let _ = write_file(&paths.state.join("weather.json"), &format!("{}\n{json}", mark(place)));
    Ok(w)
}

#[derive(Deserialize)]
struct Found {
    #[serde(default)]
    results: Vec<Candidate>,
}

#[derive(Deserialize)]
struct Candidate {
    name: String,
    latitude: f64,
    longitude: f64,
    #[serde(default)]
    admin1: String,
    #[serde(default)]
    country: String,
}

/// The cities by that name, the biggest first. The second text says which one it is.
pub fn find(name: &str) -> Res<Vec<(Place, String)>> {
    let json = ask("https://geocoding-api.open-meteo.com/v1/search", &[("name", name.trim().to_owned()), ("count", "8".into()), ("language", i18n::language())])?;
    let found: Found = serde_json::from_str(&json).map_err(|e| Failure(e.to_string()))?;
    Ok(found
        .results
        .into_iter()
        .map(|c| {
            let place = Place { name: c.name, latitude: c.latitude, longitude: c.longitude };
            (place, [c.admin1, c.country].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "))
        })
        .collect())
}

/// Roughly where the internet connection comes out. It may miss by a city.
pub fn locate() -> Res<Place> {
    #[derive(Deserialize)]
    struct Here {
        city: String,
        loc: String,
    }
    let here: Here = serde_json::from_str(&ask("https://ipinfo.io/json", &[])?).map_err(|e| Failure(e.to_string()))?;
    let (latitude, longitude) = here.loc.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).ok_or("It does not say where.")?;
    Ok(Place { name: here.city, latitude, longitude })
}

#[cfg(test)]
mod tests {
    use super::{Sky, parse};

    #[test]
    fn forecast() {
        let json = r#"{"current":{"time":"2026-12-26T18:15","temperature_2m":9.4,"apparent_temperature":7.1,"relative_humidity_2m":71,"is_day":0,"weather_code":2,"wind_speed_10m":11.2},
          "hourly":{"time":["2026-12-26T17:00","2026-12-26T18:00","2026-12-26T19:00"],"temperature_2m":[10.1,9.5,null],"weather_code":[0,2,61],"is_day":[1,0,0],"precipitation_probability":[0,5,60]},
          "daily":{"time":["2026-12-26"],"weather_code":[61],"temperature_2m_max":[13.2],"temperature_2m_min":[4.6],"precipitation_probability_max":[60],"sunrise":["2026-12-26T08:36"],"sunset":["2026-12-26T17:54"]}}"#;
        let w = parse(json).unwrap();
        assert_eq!((w.temp, w.sky, w.day), (9.4, Sky::Cloudy, false));
        // Without a temperature that hour is of no use.
        assert_eq!(w.hours.iter().map(|h| h.time.as_str()).collect::<Vec<_>>(), ["18:00"]);
        assert_eq!((w.days[0].sky, w.days[0].sunset.as_str(), w.days[0].rain), (Sky::Rain, "17:54", 60.0));
        assert!(parse("{}").is_none() && parse("oops").is_none());
    }
}

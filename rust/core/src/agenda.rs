//! The calendars added to Thunderbird, from its own databases: here they are only read,
//! from a copy, so nothing of it can be broken. It keeps there those of the internet too,
//! as recent as the last time it was open, but only with "Offline Support" ticked in the
//! properties of each one. Without it they live in its memory, out of our reach.
//!
//! Adding a mail account also adds its calendars, without that and without asking. Those are
//! noted in `user.js`, which Thunderbird reads when it starts and never writes.

use std::{
    collections::{HashMap, HashSet},
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::SystemTime,
};

use jiff::{Timestamp, ToSpan, Zoned, civil::{Date, DateTime}, tz::TimeZone};
use serde::Deserialize;

use crate::{Failure, Res, at, theme::Color};

/// Without an alarm of its own, this long before. Not those of the whole day.
const NOTICE: i64 = 10 * 60;
/// Which lines of `user.js` are ours.
const MARK: &str = "// drg";
/// Repeated ones that are worked out at once, at most.
const MOST: u16 = 1000;

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub title: String,
    pub place: String,
    pub calendar: String,
    pub color: Option<Color>,
    /// Both in the time of the computer.
    pub start: Zoned,
    pub end: Zoned,
    pub all_day: bool,
    /// When to tell, in seconds since 1970.
    pub reminders: Vec<i64>,
}

impl Event {
    /// Whether it takes part of that day.
    pub fn is_on(&self, day: Date) -> bool {
        // One that ends at midnight does not reach the next day.
        let last = if self.end > self.start { self.end.saturating_sub(1.second()) } else { self.end.clone() };
        (self.start.date()..=last.date()).contains(&day)
    }
}

#[derive(Debug, Clone, Default)]
struct Calendar {
    name: String,
    color: Option<Color>,
    hidden: bool,
    silent: bool,
    /// Of the internet, and whether there is a copy here.
    remote: bool,
    copied: bool,
    /// Whether that was ever said, yes or no.
    decided: bool,
}

#[derive(Debug, Clone)]
struct Item {
    title: String,
    place: String,
    calendar: String,
    start: Moment,
    /// In seconds.
    length: i64,
    rules: Vec<String>,
    /// Occurrences left out, or moved to an item of their own.
    skipped: HashSet<i64>,
    added: Vec<i64>,
    alarms: Vec<Alarm>,
}

/// Seconds since 1970 and how to read them.
#[derive(Debug, Clone, PartialEq)]
struct Moment {
    at: i64,
    zone: Zone,
}

#[derive(Debug, Clone, PartialEq)]
enum Zone {
    /// The same time wherever one is; the seconds are those of UTC.
    Floating,
    Day,
    Named(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Alarm {
    /// Seconds from the start, or from the end.
    Start(i64),
    End(i64),
    At(i64),
}

#[derive(Debug, Clone, Default)]
pub struct Agenda {
    calendars: HashMap<String, Calendar>,
    items: Vec<Item>,
}

/// The profiles of Thunderbird that have calendars.
fn profiles() -> Vec<PathBuf> {
    let Some(home) = env::var_os("HOME").map(PathBuf::from) else { return Vec::new() };
    let dirs = [".thunderbird", ".config/thunderbird"].into_iter().filter_map(|d| fs::read_dir(home.join(d)).ok());
    dirs.flat_map(|d| d.flatten()).map(|e| e.path()).filter(|p| p.join("calendar-data").is_dir()).collect()
}

/// Changes whenever something in there does.
pub fn stamp() -> Vec<SystemTime> {
    let files = ["prefs.js", "calendar-data/local.sqlite", "calendar-data/local.sqlite-wal", "calendar-data/cache.sqlite", "calendar-data/cache.sqlite-wal"];
    profiles().iter().flat_map(|p| files.iter().map(|f| p.join(f))).filter_map(|f| fs::metadata(f).ok()?.modified().ok()).collect()
}

/// Asks for a copy of the calendars nobody decided about, from the next time it starts.
pub fn keep_copies() -> Res<()> {
    profiles().iter().try_for_each(|p| keep_copies_in(p))
}

fn keep_copies_in(profile: &Path) -> Res<()> {
    let all = calendars(&fs::read_to_string(profile.join("prefs.js")).unwrap_or_default());
    // Half written, perhaps.
    if all.is_empty() {
        return Ok(());
    }
    let file = profile.join("user.js");
    let before = fs::read_to_string(&file).unwrap_or_default();
    let line = |id: &str| format!("user_pref(\"calendar.registry.{id}.cache.enabled\", true); {MARK}");
    // Once it is in its own settings the line goes, or unticking it there would not last.
    let mut lines: Vec<String> = before.lines().filter(|l| !l.ends_with(MARK)).map(str::to_owned).collect();
    let mut new: Vec<String> = all.iter().filter(|(_, c)| c.remote && !c.decided && !c.hidden).map(|(id, _)| line(id)).collect();
    new.sort_unstable();
    lines.extend(new);
    let after = lines.iter().map(|l| format!("{l}\n")).collect::<String>();
    if after.lines().eq(before.lines()) { Ok(()) } else { at(&file, fs::write(&file, after)) }
}

/// `scratch` is a folder of our own for the copies.
pub fn read(scratch: &Path) -> Res<Agenda> {
    let mut all = Agenda::default();
    for p in profiles() {
        all.calendars.extend(calendars(&fs::read_to_string(p.join("prefs.js")).unwrap_or_default()));
        for db in ["local.sqlite", "cache.sqlite"] {
            let from = p.join("calendar-data").join(db);
            if from.exists() {
                all.items.extend(items(&from, scratch)?);
            }
        }
    }
    let hidden = |id: &str| all.calendars.get(id).is_none_or(|c| c.hidden);
    all.items = std::mem::take(&mut all.items).into_iter().filter(|i| !hidden(&i.calendar)).collect();
    Ok(all)
}

/// `user_pref("calendar.registry.<id>.name", "Home");`
fn calendars(prefs: &str) -> HashMap<String, Calendar> {
    let mut all: HashMap<String, Calendar> = HashMap::new();
    for line in prefs.lines() {
        let Some((id, value)) = line.strip_prefix("user_pref(\"calendar.registry.").and_then(|l| l.strip_suffix(");")?.split_once("\", ")) else { continue };
        let Some((id, key)) = id.split_once('.') else { continue };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(value) else { continue };
        let c = all.entry(id.to_owned()).or_default();
        match key {
            "name" => c.name = value.as_str().unwrap_or_default().to_owned(),
            "color" => c.color = value.as_str().and_then(|s| Color::try_from(s.to_owned()).ok()),
            "disabled" => c.hidden |= value == true,
            "calendar-main-in-composite" => c.hidden |= value == false,
            "type" => c.remote = value.as_str().is_some_and(|t| t != "storage"),
            "cache.enabled" | "cache.always" => (c.copied, c.decided) = (c.copied || value == true, true),
            "suppressAlarms" => c.silent = value == true,
            _ => {}
        }
    }
    all
}

#[derive(Deserialize)]
struct Row {
    kind: String,
    cal: String,
    id: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    start: Option<i64>,
    #[serde(default)]
    end: Option<i64>,
    #[serde(default)]
    zone: Option<String>,
    #[serde(default)]
    flags: Option<i64>,
    /// Which occurrence it replaces, if it is a changed one.
    #[serde(default)]
    instance: Option<i64>,
}

/// The mark of the whole-day ones.
const ALL_DAY: i64 = 8;

/// An `offline_journal` of 4: deleted here, and not yet there.
const QUERY: &str = "
SELECT 'event' AS kind, cal_id AS cal, id, title, ical_status AS text, event_start AS start, event_end AS end, event_start_tz AS zone, flags, recurrence_id AS instance
  FROM cal_events WHERE coalesce(offline_journal, 0) <> 4
UNION ALL SELECT 'gone', cal_id, id, NULL, NULL, NULL, NULL, NULL, NULL, recurrence_id FROM cal_events WHERE offline_journal = 4
UNION ALL SELECT 'rule', cal_id, item_id, NULL, icalString, NULL, NULL, NULL, NULL, NULL FROM cal_recurrence
UNION ALL SELECT 'alarm', cal_id, item_id, NULL, icalString, NULL, NULL, NULL, NULL, recurrence_id FROM cal_alarms
UNION ALL SELECT 'place', cal_id, item_id, NULL, CAST(value AS TEXT), NULL, NULL, NULL, NULL, recurrence_id FROM cal_properties WHERE key = 'LOCATION';";

fn items(db: &Path, scratch: &Path) -> Res<Vec<Item>> {
    let dir = scratch.join("agenda");
    let _ = fs::remove_dir_all(&dir);
    at(&dir, fs::create_dir_all(&dir))?;
    let copy = dir.join("db.sqlite");
    at(db, fs::copy(db, &copy))?;
    let wal = PathBuf::from(format!("{}-wal", db.display()));
    if wal.exists() {
        at(&wal, fs::copy(&wal, dir.join("db.sqlite-wal")))?;
    }
    let r = Command::new("sqlite3").args(["-batch", "-json"]).arg(&copy).arg(QUERY).stdin(Stdio::null()).output();
    let _ = fs::remove_dir_all(&dir);
    let r = r.map_err(|e| Failure(format!("Cannot open sqlite3: {e}")))?;
    if !r.status.success() {
        let why = String::from_utf8_lossy(&r.stderr);
        // One that Thunderbird has not used yet: those of the others still count.
        return if why.contains("no such table") { Ok(Vec::new()) } else { Err(Failure(format!("{}: {}", db.display(), why.trim()))) };
    }
    if r.stdout.trim_ascii().is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<Row> = serde_json::from_slice(&r.stdout).map_err(|e| Failure(e.to_string()))?;
    Ok(gather(rows))
}

fn gather(rows: Vec<Row>) -> Vec<Item> {
    type Key = (String, String, Option<i64>);
    let mut all: HashMap<Key, Item> = HashMap::new();
    let mut skipped: HashMap<(String, String), HashSet<i64>> = HashMap::new();
    let (events, rest): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(|r| r.kind == "event" || r.kind == "gone");
    for r in events {
        let instance = r.instance.map(seconds);
        if let Some(i) = instance {
            skipped.entry((r.cal.clone(), r.id.clone())).or_default().insert(i);
        }
        let (Some(start), false) = (r.start.map(seconds), r.kind == "gone" || r.text.as_deref() == Some("CANCELLED")) else { continue };
        let zone = if r.flags.unwrap_or(0) & ALL_DAY != 0 { Zone::Day } else { zone(r.zone.as_deref().unwrap_or("floating")) };
        let length = (r.end.map_or(start, seconds) - start).max(0);
        let item = Item { title: r.title.unwrap_or_default(), place: String::new(), calendar: r.cal.clone(), start: Moment { at: start, zone }, length, rules: Vec::new(), skipped: HashSet::new(), added: Vec::new(), alarms: Vec::new() };
        all.insert((r.cal, r.id, instance), item);
    }
    for r in rest {
        let Some(item) = all.get_mut(&(r.cal, r.id, r.instance.map(seconds))) else { continue };
        let text = unfold(&r.text.unwrap_or_default());
        match r.kind.as_str() {
            "place" => item.place = text.trim().to_owned(),
            "alarm" => item.alarms.extend(alarm(&text)),
            _ => {
                for line in text.lines() {
                    if line.starts_with("RRULE") {
                        item.rules.push(line.trim().to_owned());
                    } else if line.starts_with("EXDATE") {
                        item.skipped.extend(dates(line));
                    } else if line.starts_with("RDATE") {
                        item.added.extend(dates(line));
                    }
                }
            }
        }
    }
    for ((cal, id, instance), item) in &mut all {
        if instance.is_none() && let Some(s) = skipped.get(&(cal.clone(), id.clone())) {
            item.skipped.extend(s);
        }
    }
    all.into_values().collect()
}

/// Thunderbird counts in microseconds.
fn seconds(t: i64) -> i64 {
    t.div_euclid(1_000_000)
}

/// Long lines are cut, and go on in the next one after a space.
fn unfold(s: &str) -> String {
    s.replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "")
}

/// A name such as `Europe/Madrid`, or the whole definition of the zone, which names it.
fn zone(z: &str) -> Zone {
    let name = if z.starts_with("BEGIN:VTIMEZONE") { unfold(z).lines().find_map(|l| l.strip_prefix("TZID:").map(str::to_owned)).unwrap_or_default() } else { z.to_owned() };
    if name == "floating" || TimeZone::get(&name).is_err() { Zone::Floating } else { Zone::Named(name) }
}

/// `EXDATE;TZID=Europe/Madrid:20260105T100000,20260112T100000`
fn dates(line: &str) -> Vec<i64> {
    let Some((head, values)) = line.split_once(':') else { return Vec::new() };
    let tz = head.split(';').find_map(|p| p.strip_prefix("TZID=")).and_then(|z| TimeZone::get(z.trim_matches('"')).ok()).unwrap_or(TimeZone::UTC);
    // Of a period, only its start.
    values.split(',').filter_map(|v| moment(v.trim().split('/').next()?, &tz)).collect()
}

/// `20260105T100000Z`, `20260105T100000` or `20260105`.
fn moment(v: &str, tz: &TimeZone) -> Option<i64> {
    let (v, tz) = v.strip_suffix('Z').map_or_else(|| (v, tz.clone()), |v| (v, TimeZone::UTC));
    let (day, time) = v.split_once('T').unwrap_or((v, "000000"));
    let n = |s: &str, a: usize, b: usize| s.get(a..b)?.parse::<i16>().ok();
    let dt = DateTime::new(n(day, 0, 4)?, n(day, 4, 6)? as i8, n(day, 6, 8)? as i8, n(time, 0, 2)? as i8, n(time, 2, 4)? as i8, n(time, 4, 6)? as i8, 0).ok()?;
    Some(tz.to_ambiguous_zoned(dt).compatible().ok()?.timestamp().as_second())
}

fn alarm(text: &str) -> Option<Alarm> {
    let line = text.lines().find(|l| l.starts_with("TRIGGER"))?;
    let (head, value) = line.trim().split_once(':')?;
    if value.contains('T') && value.as_bytes()[0].is_ascii_digit() {
        return moment(value, &TimeZone::UTC).map(Alarm::At);
    }
    let d = duration(value)?;
    Some(if head.contains("RELATED=END") { Alarm::End(d) } else { Alarm::Start(d) })
}

/// `-PT15M`, `P1DT2H`, `-P1W`
fn duration(v: &str) -> Option<i64> {
    let (sign, v) = v.strip_prefix('-').map_or((1, v.trim_start_matches('+')), |v| (-1, v));
    let (mut total, mut n) = (0i64, 0i64);
    for c in v.strip_prefix('P')?.chars() {
        match c {
            '0'..='9' => n = n.checked_mul(10)?.checked_add(i64::from(c as u8 - b'0'))?,
            'T' => {}
            _ => {
                let unit = match c { 'W' => 604_800, 'D' => 86_400, 'H' => 3600, 'M' => 60, 'S' => 1, _ => return None };
                total = total.checked_add(n.checked_mul(unit)?)?;
                n = 0;
            }
        }
    }
    Some(sign * total)
}

impl Moment {
    /// At another occurrence, in the time of the computer.
    fn local(&self, at: i64, here: &TimeZone) -> Option<Zoned> {
        let t = Timestamp::from_second(at).ok()?;
        match self.zone {
            Zone::Named(_) => Some(t.to_zoned(here.clone())),
            _ => here.to_ambiguous_zoned(TimeZone::UTC.to_datetime(t)).compatible().ok(),
        }
    }
}

impl Item {
    /// When it starts, each time, within those seconds.
    fn starts(&self, from: i64, to: i64) -> Vec<i64> {
        let mut all = self.added.clone();
        if self.rules.is_empty() {
            all.push(self.start.at);
        }
        for rule in &self.rules {
            match repeated(&self.start, rule, from, to) {
                Ok(v) => all.extend(v),
                // Better once than never.
                Err(e) => {
                    eprintln!("{rule}: {e}");
                    all.push(self.start.at);
                }
            }
        }
        all.retain(|t| (from..=to).contains(t) && !self.skipped.contains(t));
        all.sort_unstable();
        all.dedup();
        all
    }
}

fn repeated(start: &Moment, rule: &str, from: i64, to: i64) -> Result<Vec<i64>, String> {
    let (tz, name) = match &start.zone {
        Zone::Named(z) => (TimeZone::get(z).map_err(|e| e.to_string())?, z.as_str()),
        _ => (TimeZone::UTC, "UTC"),
    };
    // The library wants the end in UTC, and Thunderbird keeps it as it came.
    let parts = rule.trim_start_matches("RRULE").trim_start_matches(':').split(';').map(|p| {
        let Some(until) = p.strip_prefix("UNTIL=") else { return p.to_owned() };
        let whole_day = if until.contains('T') { until.to_owned() } else { format!("{until}T235959") };
        let end = moment(&whole_day, &tz).and_then(|t| Timestamp::from_second(t).ok());
        end.map_or_else(|| p.to_owned(), |t| format!("UNTIL={}", TimeZone::UTC.to_datetime(t).strftime("%Y%m%dT%H%M%SZ")))
    });
    let parts: Vec<String> = parts.collect();
    let first = tz.to_datetime(Timestamp::from_second(start.at).map_err(|e| e.to_string())?).strftime("%Y%m%dT%H%M%S");
    let head = if name == "UTC" { format!("DTSTART:{first}Z") } else { format!("DTSTART;TZID={name}:{first}") };
    let set: rrule::RRuleSet = format!("{head}\nRRULE:{}", parts.join(";")).parse().map_err(|e: rrule::RRuleError| e.to_string())?;
    let limit = |t: i64| chrono::DateTime::from_timestamp(t, 0).map(|t| t.with_timezone(&rrule::Tz::UTC)).ok_or("dates");
    Ok(set.after(limit(from)?).before(limit(to)?).all(MOST).dates.iter().map(chrono::DateTime::timestamp).collect())
}

impl Agenda {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The ones in view that Thunderbird does not keep on disk, by name: those that will be
    /// there when it starts again, or those somebody left out.
    pub fn out_of_reach(&self, soon: bool) -> Vec<&str> {
        let mut all: Vec<&str> = self.calendars.values().filter(|c| c.remote && !c.copied && !c.hidden && c.decided != soon).map(|c| c.name.as_str()).collect();
        all.sort_unstable();
        all
    }

    /// Those that take part of those days, both included, in order: first the whole-day ones.
    pub fn between(&self, from: Date, to: Date, here: &TimeZone) -> Vec<Event> {
        let edge = |d: Date| TimeZone::UTC.to_ambiguous_zoned(d.to_datetime(jiff::civil::Time::midnight())).compatible().map_or(0, |z| z.timestamp().as_second());
        let mut all = Vec::new();
        for item in &self.items {
            // With a day to spare on each side, for the time zones.
            for at in item.starts(edge(from) - 86_400 - item.length, edge(to) + 2 * 86_400) {
                let Some(start) = item.start.local(at, here) else { continue };
                let Some(end) = item.start.local(at + item.length, here) else { continue };
                let calendar = self.calendars.get(&item.calendar);
                let all_day = item.start.zone == Zone::Day;
                let (first, last) = (start.timestamp().as_second(), end.timestamp().as_second());
                // Anyone can send an invitation, and with any number in it.
                let mut reminders: Vec<i64> = item.alarms.iter().filter_map(|a| match a { Alarm::Start(d) => first.checked_add(*d), Alarm::End(d) => last.checked_add(*d), Alarm::At(t) => Some(*t) }).collect();
                if reminders.is_empty() && !all_day {
                    reminders.push(first - NOTICE);
                }
                if calendar.is_some_and(|c| c.silent) {
                    reminders.clear();
                }
                let e = Event { title: item.title.clone(), place: item.place.clone(), calendar: calendar.map(|c| c.name.clone()).unwrap_or_default(), color: calendar.and_then(|c| c.color), start, end, all_day, reminders };
                let last = if e.end > e.start { e.end.saturating_sub(1.second()).date() } else { e.end.date() };
                if e.start.date() <= to && last >= from {
                    all.push(e);
                }
            }
        }
        all.sort_by(|a, b| (a.start.date(), !a.all_day, &a.start, &a.title).cmp(&(b.start.date(), !b.all_day, &b.start, &b.title)));
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = r##"user_pref("calendar.registry.c1.name", "Casa \"grande\"");
user_pref("calendar.registry.c1.color", "#3a7bd5");
user_pref("calendar.registry.c2.name", "Off");
user_pref("calendar.registry.c2.disabled", true);
"##;

    fn us(s: &str, tz: &str) -> i64 {
        moment(s, &TimeZone::get(tz).unwrap()).unwrap() * 1_000_000
    }

    /// The tables as Thunderbird makes them: calStorageUpgrade.sys.mjs, version 23.
    fn agenda(inserts: &str) -> Agenda {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("local.sqlite");
        let sql = format!(
            "CREATE TABLE cal_events (cal_id TEXT, id TEXT, time_created INTEGER, last_modified INTEGER, title TEXT, priority INTEGER, privacy TEXT, ical_status TEXT, flags INTEGER, event_start INTEGER, event_end INTEGER, event_stamp INTEGER, event_start_tz TEXT, event_end_tz TEXT, recurrence_id INTEGER, recurrence_id_tz TEXT, alarm_last_ack INTEGER, offline_journal INTEGER);
             CREATE TABLE cal_recurrence (item_id TEXT, cal_id TEXT, icalString TEXT);
             CREATE TABLE cal_alarms (cal_id TEXT, item_id TEXT, recurrence_id INTEGER, recurrence_id_tz TEXT, icalString TEXT);
             CREATE TABLE cal_properties (item_id TEXT, key TEXT, value BLOB, recurrence_id INTEGER, recurrence_id_tz TEXT, cal_id TEXT);
             {inserts}"
        );
        assert!(Command::new("sqlite3").arg(&db).arg(sql).status().unwrap().success());
        Agenda { calendars: calendars(HOME), items: items(&db, d.path()).unwrap() }
    }

    fn event(id: &str, title: &str, flags: i64, start: i64, end: i64, tz: &str, instance: Option<i64>) -> String {
        format!("INSERT INTO cal_events (cal_id, id, title, flags, event_start, event_end, event_start_tz, recurrence_id) VALUES ('c1', '{id}', '{title}', {flags}, {start}, {end}, '{tz}', {});", instance.map_or("NULL".into(), |i| i.to_string()))
    }

    fn day(s: &str) -> Date {
        s.parse().unwrap()
    }

    #[test]
    fn weekly_with_changes_and_summer_time() {
        let m = "Europe/Madrid";
        let sql = [
            event("a", "Clase", 0, us("20260316T100000", m), us("20260316T110000", m), m, None),
            "INSERT INTO cal_recurrence VALUES ('a', 'c1', 'RRULE:FREQ=WEEKLY;UNTIL=20260420;BYDAY=MO\r\n'), ('a', 'c1', 'EXDATE;TZID=Europe/Madrid:20260323T100000\r\n');".into(),
            // The one of April 6 was moved to the 7th.
            event("a", "Clase movida", 0, us("20260407T120000", m), us("20260407T130000", m), m, Some(us("20260406T100000", m))),
            "INSERT INTO cal_alarms VALUES ('c1', 'a', NULL, NULL, 'BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER;VALUE=DURATION:-PT15M\r\nEND:VALARM\r\n');".into(),
            "INSERT INTO cal_properties (item_id, cal_id, key, value) VALUES ('a', 'c1', 'LOCATION', 'Aula 3');".into(),
        ]
        .concat();
        let a = agenda(&sql);
        let here = TimeZone::get(m).unwrap();
        let all = a.between(day("2026-03-01"), day("2026-05-31"), &here);
        let seen: Vec<String> = all.iter().map(|e| format!("{} {}", e.title, e.start.strftime("%m-%d %H:%M"))).collect();
        // The hour stays the same when the clocks change, on March 29.
        assert_eq!(seen, ["Clase 03-16 10:00", "Clase 03-30 10:00", "Clase movida 04-07 12:00", "Clase 04-13 10:00", "Clase 04-20 10:00"]);
        assert_eq!((all[0].place.as_str(), all[0].calendar.as_str()), ("Aula 3", "Casa \"grande\""));
        assert_eq!(all[0].reminders, [all[0].start.timestamp().as_second() - 900]);
        assert_eq!(all[2].reminders, [all[2].start.timestamp().as_second() - NOTICE]);
        // Seen from somewhere else.
        let there = a.between(day("2026-03-16"), day("2026-03-16"), &TimeZone::get("America/New_York").unwrap());
        assert_eq!(there[0].start.strftime("%H:%M").to_string(), "05:00");
    }

    #[test]
    fn a_reminder_out_of_this_world() {
        let start = us("20260105T100000", "UTC");
        for trigger in ["PT9223372036854775000S", "RELATED=END:P106751991167300D"] {
            let line = if trigger.starts_with('P') { format!("TRIGGER:{trigger}") } else { format!("TRIGGER;{trigger}") };
            let sql = [event("a", "Trap", 0, start, start + 3_600_000_000, "UTC", None), format!("INSERT INTO cal_alarms VALUES ('c1', 'a', NULL, NULL, 'BEGIN:VALARM\r\n{line}\r\nEND:VALARM\r\n');")].concat();
            let all = agenda(&sql).between(day("2026-01-05"), day("2026-01-05"), &TimeZone::UTC);
            // It is told as if it had none.
            assert_eq!(all[0].reminders, [start / 1_000_000 - NOTICE], "{trigger}");
        }
    }

    #[test]
    fn whole_days() {
        let sql = [event("b", "Viaje", ALL_DAY, us("20261230", "UTC"), us("20270102", "UTC"), "floating", None), event("c", "Cumple", ALL_DAY | 16, us("20200229", "UTC"), us("20200301", "UTC"), "floating", None), "INSERT INTO cal_recurrence VALUES ('c', 'c1', 'RRULE:FREQ=YEARLY');".into()].concat();
        let a = agenda(&sql);
        for tz in ["Europe/Madrid", "Pacific/Auckland", "America/Los_Angeles"] {
            let here = TimeZone::get(tz).unwrap();
            let on = |d: &str| a.between(day(d), day(d), &here).len();
            assert_eq!([on("2026-12-29"), on("2026-12-30"), on("2027-01-01"), on("2027-01-02")], [0, 1, 1, 0], "{tz}");
            assert_eq!((on("2028-02-29"), on("2027-03-01")), (1, 0));
            let trip = &a.between(day("2026-12-31"), day("2026-12-31"), &here)[0];
            assert!(trip.all_day && trip.reminders.is_empty() && trip.is_on(day("2027-01-01")) && !trip.is_on(day("2027-01-02")));
        }
    }

    #[test]
    fn one_not_used_yet() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("local.sqlite");
        assert!(Command::new("sqlite3").arg(&db).arg("CREATE TABLE cal_metadata (a)").status().unwrap().success());
        assert!(items(&db, d.path()).unwrap().is_empty());
        fs::write(&db, "something else entirely, and long enough").unwrap();
        assert!(items(&db, d.path()).is_err());
    }

    #[test]
    fn small_parts() {
        assert_eq!((duration("-PT15M"), duration("P1DT2H"), duration("-P1W"), duration("x")), (Some(-900), Some(93_600), Some(-604_800), None));
        assert_eq!(alarm("BEGIN:VALARM\nTRIGGER;VALUE=DATE-TIME:20260105T100000Z\n"), Some(Alarm::At(1_767_607_200)));
        assert_eq!(alarm("TRIGGER;RELATED=END:PT0S"), Some(Alarm::End(0)));
        assert_eq!(zone("BEGIN:VTIMEZONE\r\nTZID:Europe/Paris\r\n"), Zone::Named("Europe/Paris".into()));
        assert!(calendars(HOME)["c2"].hidden);
    }

    #[test]
    fn those_without_a_copy() {
        let one = |id: &str, more: &str| format!("user_pref(\"calendar.registry.{id}.name\", \"{id}\");\nuser_pref(\"calendar.registry.{id}.type\", \"caldav\");\n{more}");
        let set = |id: &str, key: &str, value: bool| format!("user_pref(\"calendar.registry.{id}.{key}\", {value});\n");
        let prefs = [one("b", ""), one("a", &set("a", "cache.enabled", false)), one("copied", &set("copied", "cache.enabled", true)), one("off", &set("off", "disabled", true))].concat();
        let home = "user_pref(\"calendar.registry.home.type\", \"storage\");";
        let a = Agenda { calendars: calendars(&format!("{prefs}{home}")), items: Vec::new() };
        assert_eq!((a.out_of_reach(true), a.out_of_reach(false)), (vec!["b"], vec!["a"]));
        assert_eq!(a.calendars.len(), 5);

        let d = tempfile::tempdir().unwrap();
        let file = |n: &str| d.path().join(n);
        let after = |prefs: &str| {
            fs::write(file("prefs.js"), prefs).unwrap();
            keep_copies_in(d.path()).unwrap();
            fs::read_to_string(file("user.js")).unwrap_or_default()
        };
        assert_eq!(after(home), "");
        let mine = "user_pref(\"mail.mine\", 1);\n";
        fs::write(file("user.js"), mine).unwrap();
        let asked = format!("{mine}{}", set("b", "cache.enabled", true).replace('\n', " // drg\n"));
        assert_eq!((after(&prefs), after(&prefs), after("")), (asked.clone(), asked.clone(), asked));
        // Thunderbird took it, and somebody may untick it now.
        assert_eq!(after(&format!("{prefs}{}", set("b", "cache.enabled", true))), mine);
    }
}

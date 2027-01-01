//! The health of the computer: its disks, the room left in them and the firmware there is for
//! it. What needs root is written down each day by drg-health.service: system/health.sh.

use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use drg_core::{
    Failure, Res,
    details::{self, Space},
};
use iced::futures::Stream;
use serde::{Deserialize, Serialize};

use crate::feeds::worker;

const STATE: &str = "/var/lib/drg/health.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Health {
    /// Seconds since 1970. 0: never.
    pub checked: i64,
    pub disks: Vec<Disk>,
    /// Nothing until fwupd answers for the first time.
    pub firmware: Option<Vec<Firmware>>,
    /// The last time, fwupd did not answer.
    pub firmware_failed: bool,
}

/// From the best to the worst.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// It was not turning, and it is not woken up for this.
    Asleep,
    /// It does not tell, as many that go by USB.
    #[default]
    Unknown,
    Ok,
    /// It has written all that its maker promised.
    Worn,
    /// It has damaged parts.
    Errors,
    /// The disk itself says that it is about to break.
    Failing,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Disk {
    pub id: String,
    /// `sda`, `nvme0n1`.
    pub name: String,
    pub model: String,
    pub state: State,
    pub errors: u64,
    /// How much of what its maker promised is spent, in hundredths. It may go past 100.
    pub worn: Option<u64>,
    pub hours: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Firmware {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub old: String,
    pub new: String,
    pub urgent: bool,
}

/// How little room is left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Room {
    Low,
    /// The next update may not fit.
    Out,
}

const GB: u64 = 1_000_000_000;

/// Both things have to be little: 5% of a large disk is a lot, and 10 GB of a small one too.
pub fn room(s: &Space) -> Option<Room> {
    let under = |percent: u64, most: u64| s.free < most && s.free < s.total / 100 * percent;
    if under(3, 2 * GB) {
        Some(Room::Out)
    } else if under(10, 15 * GB) {
        Some(Room::Low)
    } else {
        None
    }
}

/// Enough to tell again when it runs low another time, and not at each coming and going.
fn has_plenty(s: &Space) -> bool {
    s.free >= 20 * GB || s.free >= s.total / 100 * 15
}

#[derive(Debug, Clone)]
pub enum Update {
    Health(Health),
    Spaces(Vec<Space>),
}

pub fn watch() -> impl Stream<Item = Update> {
    worker("health", |emit| {
        let (mut before, mut rooms, mut looked) = (None, None, None::<Instant>);
        loop {
            let when = fs::metadata(STATE).and_then(|m| m.modified()).ok();
            if when.is_some() && when != before {
                before = when;
                if let Some(h) = read(Path::new(STATE)) && !emit(Update::Health(h)) {
                    return;
                }
            }
            if looked.is_none_or(|l| l.elapsed() >= Duration::from_secs(60)) {
                looked = Some(Instant::now());
                let all = details::spaces();
                // The bar is drawn again with each one of these: only if it means something.
                let now: Vec<_> = all.iter().map(|s| (s.place.clone(), room(s), has_plenty(s))).collect();
                if rooms.as_ref() != Some(&now) {
                    rooms = Some(now);
                    if !emit(Update::Spaces(all)) {
                        return;
                    }
                }
            }
            thread::sleep(Duration::from_secs(5));
        }
    })
}

fn read(file: &Path) -> Option<Health> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

/// Looks again now. It comes back when it is done.
pub fn check() -> Res<()> {
    let r = Command::new("systemctl").args(["start", "drg-health.service"]).stdin(Stdio::null()).output().map_err(|e| Failure(e.to_string()))?;
    if r.status.success() { Ok(()) } else { Err(Failure(String::from_utf8_lossy(&r.stderr).lines().next().unwrap_or("systemctl").to_owned())) }
}

/// What has been told already, so as not to tell it at each start.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Told {
    /// By disk: how it was, its errors and the day.
    disks: BTreeMap<String, (State, u64, String)>,
    /// The version of each one.
    firmware: BTreeMap<String, String>,
    rooms: BTreeMap<String, Room>,
}

impl Told {
    pub fn load(file: &Path) -> Self {
        fs::read(file).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self, file: &Path) {
        if let Ok(text) = serde_json::to_string(self) {
            let _ = drg_core::paths::write_file(file, &text);
        }
    }

    /// The disks that deserve a notice now: when they get worse, and one about to break, each day.
    pub fn disks<'a>(&mut self, h: &'a Health, today: &str) -> Vec<&'a Disk> {
        let mut news = Vec::new();
        for d in &h.disks {
            // Nothing was found out about these, so what was told still holds.
            if d.state <= State::Unknown {
                continue;
            }
            let before = self.disks.get(&d.id);
            let worse = before.is_none_or(|(state, errors, _)| d.state > *state || d.errors > *errors);
            let again = d.state == State::Failing && before.is_none_or(|(_, _, day)| day != today);
            if d.state > State::Ok && (worse || again) {
                news.push(d);
            }
            if worse || again || before.is_some_and(|(state, ..)| *state != d.state) {
                self.disks.insert(d.id.clone(), (d.state, d.errors, today.to_owned()));
            }
        }
        news
    }

    /// Each new version, once.
    pub fn firmware<'a>(&mut self, h: &'a Health) -> Vec<&'a Firmware> {
        let news: Vec<_> = h.firmware.iter().flatten().filter(|f| self.firmware.get(&f.id) != Some(&f.new)).collect();
        for f in &news {
            self.firmware.insert(f.id.clone(), f.new.clone());
        }
        news
    }

    pub fn spaces<'a>(&mut self, all: &'a [Space]) -> Vec<(&'a Space, Room)> {
        let mut news = Vec::new();
        for s in all {
            match room(s) {
                Some(r) if self.rooms.get(&s.place).is_none_or(|told| r > *told) => {
                    self.rooms.insert(s.place.clone(), r);
                    news.push((s, r));
                }
                None if has_plenty(s) => drop(self.rooms.remove(&s.place)),
                _ => {}
            }
        }
        news
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disk(state: State, errors: u64) -> Health {
        Health { disks: vec![Disk { id: "a".into(), state, errors, ..Disk::default() }], ..Health::default() }
    }

    #[test]
    fn what_the_service_writes() {
        let h: Health = serde_json::from_str(r#"{"checked":5,"disks":[{"id":"a","name":"sda","model":"X","errors":3,"worn":null,"hours":10,"state":"errors"},{}],"firmware":[{"id":"f","name":"Webcam","vendor":"ACME","old":"1","new":"2","urgent":true}],"firmware_failed":false}"#).unwrap();
        assert_eq!((h.disks[0].state, h.disks[0].errors, h.disks[1].state, h.firmware.unwrap()[0].urgent), (State::Errors, 3, State::Unknown, true));
    }

    #[test]
    fn disks_when_they_get_worse() {
        let mut told = Told::default();
        let mut news = |h: Health, day: &str| told.disks(&h, day).len();
        assert_eq!(news(disk(State::Ok, 0), "1"), 0);
        assert_eq!(news(disk(State::Errors, 2), "1"), 1);
        assert_eq!(news(disk(State::Errors, 2), "2"), 0);
        assert_eq!(news(disk(State::Asleep, 0), "2"), 0);
        assert_eq!(news(disk(State::Errors, 3), "2"), 1);
        // One that is about to break, each day, until it is changed.
        assert_eq!((news(disk(State::Failing, 3), "2"), news(disk(State::Failing, 3), "2"), news(disk(State::Failing, 3), "3")), (1, 0, 1));
        assert_eq!((news(disk(State::Ok, 3), "3"), news(disk(State::Errors, 3), "3")), (0, 1));
    }

    #[test]
    fn firmware_once() {
        let of = |new: &str| Health { firmware: Some(vec![Firmware { id: "f".into(), new: new.into(), ..Firmware::default() }]), ..Health::default() };
        let mut told = Told::default();
        assert_eq!((told.firmware(&of("2")).len(), told.firmware(&of("2")).len(), told.firmware(&of("3")).len()), (1, 0, 1));
        let text = serde_json::to_string(&told).unwrap();
        assert_eq!(serde_json::from_str::<Told>(&text).unwrap(), told);
    }

    #[test]
    fn running_out_of_room() {
        let of = |free: u64, total: u64| Space { place: "/".into(), free: free * GB / 10, total: total * GB };
        let rooms = [(200, 1000), (140, 1000), (19, 1000), (40, 30), (20, 30), (8, 30), (1, 1)].map(|(f, t)| room(&of(f, t)));
        assert_eq!(rooms, [None, Some(Room::Low), Some(Room::Out), None, Some(Room::Low), Some(Room::Out), None]);

        let mut told = Told::default();
        let mut news = |free: u64| told.spaces(&[of(free, 500)]).first().map(|(_, r)| *r);
        assert_eq!((news(140), news(139), news(160), news(140)), (Some(Room::Low), None, None, None));
        assert_eq!((news(10), news(140), news(10)), (Some(Room::Out), None, None));
        assert_eq!((news(900), news(140)), (None, Some(Room::Low)));
    }
}

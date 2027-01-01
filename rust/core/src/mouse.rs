//! The wireless mice: the battery of any of them, from the kernel, and the DPI and the polling
//! rate of Logitech's Superlight, asked of the mouse itself in its language, HID++ 2.0.
//!
//! Nothing stays open. An open `hidraw` gets each movement, up to 8000 a second, so it is only
//! for the milliseconds that a question takes.

use std::{
    fmt, fs,
    fs::{File, OpenOptions},
    io::{ErrorKind, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process,
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::OFlags,
};
use serde::Deserialize;

use crate::{
    Failure,
    settings::Prefs,
    system::{children, integer, text},
};

/// How long a mouse has to answer. Awake, it takes one or two milliseconds.
const PATIENCE: Duration = Duration::from_millis(400);
const LOGITECH: u32 = 0x046d;
/// The polling rates there are, in hertz.
pub const RATES: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
/// The DPI that the settings accept. Each mouse says which ones it has.
pub const DPI: std::ops::RangeInclusive<u16> = 50..=60_000;

// ── The battery ──

/// That of a mouse that is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Charge {
    pub percent: u8,
    pub charging: bool,
}

/// Of any brand: Linux knows it for whoever speaks its language.
pub fn battery() -> Option<Charge> {
    battery_at(Path::new("/"))
}

fn battery_at(root: &Path) -> Option<Charge> {
    children(&root.join("sys/class/power_supply")).iter().find_map(|d| {
        let word = |f: &str| text(&d.join(f));
        // Off or out of reach, what it says is old.
        if word("scope")? != "Device" || word("online").is_some_and(|o| o == "0") || !is_mouse(&d.join("device")) {
            return None;
        }
        let percent = integer(&d.join("capacity"))?.min(100) as u8;
        Some(Charge { percent, charging: word("status").is_some_and(|s| s == "Charging" || s == "Full") })
    })
}

/// It moves sideways and up and down, which keyboards and headsets do not.
fn is_mouse(device: &Path) -> bool {
    children(&device.join("input")).iter().any(|i| {
        let axes = text(&i.join("capabilities/rel")).unwrap_or_default();
        axes.rsplit(' ').next().and_then(|w| u64::from_str_radix(w, 16).ok()).is_some_and(|bits| bits & 3 == 3)
    })
}

// ── Which ones there are ──

#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    /// In the settings.
    pub id: &'static str,
    pub name: &'static str,
    /// Its numbers through the receiver and with the cable. system/72-drg-mouse.rules lets
    /// whoever is at the computer talk to these, and only to these.
    wireless: u32,
    cable: u32,
}

/// With no more buttons than the usual ones: what drg chooses takes the place of the profile
/// kept in the mouse, and in others that is where their buttons are.
pub const MODELS: [Model; 3] = [
    Model { id: "g-pro-wireless", name: "G Pro Wireless", wireless: 0x4079, cable: 0xc088 },
    Model { id: "superlight", name: "Pro X Superlight", wireless: 0x4093, cable: 0xc094 },
    Model { id: "superlight-2", name: "Pro X Superlight 2", wireless: 0x40a9, cable: 0xc09b },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mouse {
    pub model: &'static Model,
    wireless: bool,
    node: PathBuf,
}

pub fn find() -> Vec<Mouse> {
    find_at(Path::new("/"))
}

fn find_at(root: &Path) -> Vec<Mouse> {
    let mut all: Vec<Mouse> = children(&root.join("sys/class/hidraw")).iter().filter_map(|d| {
        let about = text(&d.join("device/uevent"))?;
        // `HID_ID=0003:0000046D:000040A9`
        let mut id = about.lines().find_map(|l| l.strip_prefix("HID_ID="))?.split(':').skip(1).map(|n| u32::from_str_radix(n, 16).ok());
        let (maker, product) = (id.next()??, id.next()??);
        let model = MODELS.iter().find(|m| maker == LOGITECH && (product == m.wireless || product == m.cable))?;
        // With the cable it is several devices, and only one of them answers: the one with
        // the long messages of HID++, number 0x11.
        let speaks = fs::read(d.join("device/report_descriptor")).ok()?.windows(2).any(|w| w == [0x85, 0x11]);
        speaks.then(|| Mouse { model, wireless: product == model.wireless, node: root.join("dev").join(d.file_name().unwrap_or_default()) })
    }).collect();
    // With the cable in, the receiver goes on saying that it is there, but it does not answer.
    all.sort_by_key(|m| m.wireless);
    all
}

// ── HID++ ──

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Asleep, off or too far.
    Away,
    /// Without the rule of udev, only root can talk to it.
    NotAllowed,
    /// It says no, or something that makes no sense.
    Refused,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Away => "The mouse does not answer. Move it, so that it wakes up, and try again.",
            Self::NotAllowed => "There is no permission to talk to the mouse. \"drg update\" gives it.",
            Self::Refused => "The mouse did not accept it.",
        })
    }
}

impl From<Problem> for Failure {
    fn from(p: Problem) -> Self {
        Self(p.to_string())
    }
}

type Answer<T> = Result<T, Problem>;

/// What carries the messages: the mouse or, in the tests, one made up.
trait Wire {
    fn send(&mut self, message: &[u8]) -> Answer<()>;
    /// The next message, whatever it is, and how much there is of it.
    fn next(&mut self, message: &mut [u8; 64], until: Instant) -> Answer<usize>;
}

fn lost(e: &std::io::Error) -> Problem {
    if e.kind() == ErrorKind::PermissionDenied { Problem::NotAllowed } else { Problem::Away }
}

impl Wire for File {
    fn send(&mut self, message: &[u8]) -> Answer<()> {
        self.write_all(message).map_err(|e| lost(&e))
    }

    fn next(&mut self, message: &mut [u8; 64], until: Instant) -> Answer<usize> {
        loop {
            match self.read(message) {
                Ok(n) if n > 0 => return Ok(n),
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                _ => return Err(Problem::Away),
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Problem::Away);
            }
            let left = Timespec::try_from(left).map_err(|_| Problem::Away)?;
            let _ = poll(&mut [PollFd::new(self, PollFlags::IN)], Some(&left));
        }
    }
}

/// The features of HID++ that matter here. Each mouse has them under another number.
const DPI_ONE: u16 = 0x2201;
/// The one of the Superlight 2, which may have a DPI for each axis.
const DPI_TWO: u16 = 0x2202;
const RATE_ONE: u16 = 0x8060;
/// The one that goes over 1000 Hz.
const RATE_TWO: u16 = 0x8061;
const PROFILES: u16 = 0x8100;

/// Who decides, for `PROFILES`: the profile kept in the mouse or the computer.
const BY_ITSELF: u8 = 1;
const BY_COMPUTER: u8 = 2;

struct Talk<W> {
    wire: W,
    /// It comes back in the answer. A different one each time, so that an answer that is late,
    /// or for another program, is not taken for this one.
    tag: u8,
    wireless: bool,
}

impl<W: Wire> Talk<W> {
    fn new(wire: W, wireless: bool) -> Self {
        Self { wire, tag: process::id() as u8, wireless }
    }

    fn ask(&mut self, feature: u8, function: u8, what: &[u8]) -> Answer<[u8; 16]> {
        /// "I am busy."
        const BUSY: u8 = 8;
        for _ in 0..4 {
            match self.ask_once(feature, function, what)? {
                Ok(answer) => return Ok(answer),
                Err(BUSY) => thread::sleep(Duration::from_millis(10)),
                Err(_) => return Err(Problem::Refused),
            }
        }
        Err(Problem::Away)
    }

    /// The error inside is the number that the mouse gives.
    fn ask_once(&mut self, feature: u8, function: u8, what: &[u8]) -> Answer<Result<[u8; 16], u8>> {
        // 0 is for what the mouse says on its own, and 1 is the one of Linux.
        self.tag = if (2..15).contains(&self.tag) { self.tag + 1 } else { 2 };
        let code = function << 4 | self.tag;
        let mut message = [0; 20];
        // Linux puts the number of the mouse in the receiver in place of the 0xff.
        message[..4].copy_from_slice(&[0x11, 0xff, feature, code]);
        message[4..4 + what.len()].copy_from_slice(what);
        self.wire.send(&message)?;
        let until = Instant::now() + PATIENCE;
        let mut m = [0; 64];
        loop {
            let n = self.wire.next(&mut m, until)?;
            // The rest are movements, clicks and answers to others.
            match m[..n] {
                [0x11, _, f, c, ref rest @ ..] if f == feature && c == code && rest.len() >= 16 => {
                    let mut answer = [0; 16];
                    answer.copy_from_slice(&rest[..16]);
                    return Ok(Ok(answer));
                }
                [0x11, _, 0xff, f, c, why, ..] if f == feature && c == code => return Ok(Err(why)),
                // This one is of the receiver: the mouse is not there.
                [0x10, _, 0x8f, f, c, ..] if f == feature && c == code => return Err(Problem::Away),
                _ => {}
            }
        }
    }

    /// Its number in this mouse, if it has it.
    fn number(&mut self, feature: u16) -> Answer<Option<u8>> {
        let [hi, lo] = feature.to_be_bytes();
        Ok(Some(self.ask(0, 0, &[hi, lo])?[0]).filter(|n| *n != 0))
    }

    /// The first of both that it has, and whether it is the new one.
    fn either(&mut self, new: u16, old: u16) -> Answer<(u8, bool)> {
        if let Some(n) = self.number(new)? {
            return Ok((n, true));
        }
        Ok((self.number(old)?.ok_or(Problem::Refused)?, false))
    }

    fn dpi(&mut self, (number, new): (u8, bool)) -> Answer<(u16, [u8; 16])> {
        let a = self.ask(number, if new { 5 } else { 2 }, &[0])?;
        let (now, usual) = (u16::from_be_bytes([a[1], a[2]]), u16::from_be_bytes([a[3], a[4]]));
        Ok((if now == 0 { usual } else { now }, a))
    }

    fn set_dpi(&mut self, (number, new): (u8, bool), dpi: u16, before: &[u8; 16]) -> Answer<()> {
        let [hi, lo] = dpi.to_be_bytes();
        if !new {
            return self.ask(number, 3, &[0, hi, lo]).map(drop);
        }
        // The second byte of what it can do: whether it has a DPI for the other axis, and
        // whether the height at which it stops reading is chosen, which stays as it is.
        let can = self.ask(number, 1, &[0])?[2];
        let (y_hi, y_lo) = if can & 1 != 0 { (hi, lo) } else { (0, 0) };
        let height = if can & 2 != 0 { before[9] } else { 0 };
        self.ask(number, 6, &[0, hi, lo, y_hi, y_lo, height]).map(drop)
    }

    fn dpis(&mut self, (number, new): (u8, bool)) -> Answer<Steps> {
        if !new {
            return Ok(Steps::parse(&self.ask(number, 1, &[0])?[1..]));
        }
        let mut all = Vec::new();
        // It comes in pages, and a figure may begin in one and end in the next.
        for page in 0..32 {
            all.extend_from_slice(&self.ask(number, 2, &[0, 0, page])?[3..]);
            if all.as_chunks::<2>().0.contains(&[0, 0]) {
                break;
            }
        }
        Ok(Steps::parse(&all))
    }

    /// The new ones tell apart the cable and the radio.
    fn rate(&mut self, (number, new): (u8, bool)) -> Answer<u16> {
        if new {
            let n = self.ask(number, 2, &[u8::from(self.wireless)])?[0];
            return RATES.get(usize::from(n)).copied().ok_or(Problem::Refused);
        }
        // In milliseconds from one to the next.
        Ok(1000 / u16::from(self.ask(number, 1, &[])?[0].max(1)))
    }

    fn set_rate(&mut self, (number, new): (u8, bool), rate: u16) -> Answer<()> {
        if new {
            let n = RATES.iter().position(|r| *r == rate).ok_or(Problem::Refused)?;
            return self.ask(number, 3, &[n as u8]).map(drop);
        }
        self.ask(number, 2, &[(1000 / rate.max(125)).max(1) as u8]).map(drop)
    }

    fn rates(&mut self, (number, new): (u8, bool)) -> Answer<Vec<u16>> {
        if new {
            let a = self.ask(number, 1, &[])?;
            let bits = u16::from_be_bytes([a[0], a[1]]);
            return Ok(RATES.into_iter().enumerate().filter(|(n, _)| bits >> n & 1 == 1).map(|(_, r)| r).collect());
        }
        let bits = self.ask(number, 0, &[])?[0];
        Ok(RATES.into_iter().filter(|r| *r <= 1000 && bits >> (1000 / r - 1) & 1 == 1).collect())
    }

    fn look(&mut self, model: &'static Model) -> Answer<Seen> {
        let (dpi, rate) = (self.either(DPI_TWO, DPI_ONE)?, self.either(RATE_TWO, RATE_ONE)?);
        let now = Choice { dpi: self.dpi(dpi)?.0, rate: self.rate(rate)? };
        let by_itself = match self.number(PROFILES)? {
            Some(p) => self.ask(p, 2, &[])?[0] != BY_COMPUTER,
            None => false,
        };
        Ok(Seen { model, now, by_itself, dpis: self.dpis(dpi)?, rates: self.rates(rate)? })
    }

    /// Writes only what is not that way yet: after each rest of the mouse, this is asked again.
    fn put(&mut self, want: Choice) -> Answer<()> {
        let (dpi, rate) = (self.either(DPI_TWO, DPI_ONE)?, self.either(RATE_TWO, RATE_ONE)?);
        // With its own profile in charge, it would go back to that one.
        if let Some(p) = self.number(PROFILES)? && self.ask(p, 2, &[])?[0] != BY_COMPUTER {
            self.ask(p, 1, &[BY_COMPUTER])?;
        }
        if self.rate(rate)? != want.rate {
            self.set_rate(rate, want.rate)?;
        }
        let (now, all) = self.dpi(dpi)?;
        if now != want.dpi {
            self.set_dpi(dpi, want.dpi, &all)?;
        }
        Ok(())
    }

    fn let_go(&mut self) -> Answer<()> {
        match self.number(PROFILES)? {
            Some(p) => self.ask(p, 1, &[BY_ITSELF]).map(drop),
            None => Ok(()),
        }
    }
}

// ── What can be asked of it ──

/// What is chosen for a mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub dpi: u16,
    /// In hertz.
    pub rate: u16,
}

/// How a mouse is, and how it could be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub model: &'static Model,
    pub now: Choice,
    /// The profile kept inside decides, not the computer.
    pub by_itself: bool,
    pub dpis: Steps,
    /// From the slowest one. Those of the Superlight 2 depend on its receiver and its cable.
    pub rates: Vec<u16>,
}

/// The DPI a mouse has: from one to another, in steps of so many.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Steps(Vec<(u16, u16, u16)>);

impl Steps {
    /// Figures of two bytes, until a zero. One that begins with three ones is not a DPI but
    /// the step from the one before to the one after.
    fn parse(bytes: &[u8]) -> Self {
        let mut all: Vec<(u16, u16, u16)> = Vec::new();
        let mut numbers = bytes.as_chunks::<2>().0.iter().map(|b| u16::from_be_bytes(*b)).take_while(|n| *n != 0);
        while let Some(n) = numbers.next() {
            if n >> 13 != 7 {
                all.push((n, n, 1));
            } else if let (Some(&(_, from, _)), Some(to)) = (all.last(), numbers.next()) && to > from {
                all.push((from, to, (n & 0x1fff).max(1)));
            }
        }
        Self(all)
    }

    /// The closest one that it has.
    pub fn nearest(&self, dpi: u16) -> Option<u16> {
        let near = |&(from, to, step): &(u16, u16, u16)| {
            let n = dpi.clamp(from, to) - from;
            // Half a step up, without going past the end.
            from + ((n + step / 2).min(to - from) / step) * step
        };
        self.0.iter().map(near).min_by_key(|n| n.abs_diff(dpi))
    }
}

/// One at a time: two at once would get in each other's way.
fn with<T>(m: &Mouse, job: impl FnOnce(&mut Talk<File>) -> Answer<T>) -> Answer<T> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let file = OpenOptions::new().read(true).write(true).custom_flags(OFlags::NONBLOCK.bits() as i32).open(&m.node).map_err(|e| lost(&e))?;
    job(&mut Talk::new(file, m.wireless))
}

/// The first one that answers. `None`: there is none of these.
pub fn look() -> Option<Answer<Seen>> {
    let mut last = None;
    for m in find() {
        let seen = with(&m, |t| t.look(m.model));
        if seen.is_ok() {
            return Some(seen);
        }
        last = last.or(Some(seen));
    }
    last
}

/// Leaves it that way until it is switched off. `None`: as the profile kept inside says.
pub fn put(model: &Model, want: Option<Choice>) -> Answer<()> {
    let mut how = Err(Problem::Away);
    for m in find().iter().filter(|m| m.model == model) {
        how = with(m, |t| match want {
            Some(w) => t.put(w),
            None => t.let_go(),
        });
        if how.is_ok() {
            break;
        }
    }
    how
}

/// What was chosen for the ones that are here. The mouse forgets it each time it rests.
pub fn put_chosen(prefs: &Prefs) -> Answer<()> {
    let mut models: Vec<&Model> = find().iter().map(|m| m.model).collect();
    models.dedup();
    models.into_iter().filter_map(|m| Some((m, *prefs.mice.get(m.id)?))).map(|(m, want)| put(m, Some(want))).fold(Ok(()), Result::and)
}

#[cfg(test)]
mod tests {
    use std::{collections::VecDeque, fs, time::Instant};

    use super::{Answer, BY_COMPUTER, BY_ITSELF, Charge, Choice, MODELS, Problem, Seen, Steps, Talk, Wire, battery_at, find_at};

    /// A mouse as the two models are, by what their owners published of them.
    struct Fake {
        new: bool,
        dpi: u16,
        rate: u8,
        mode: u8,
        height: u8,
        busy: u8,
        asleep: bool,
        out: VecDeque<Vec<u8>>,
        /// The ones that change something.
        written: Vec<(u8, u8)>,
    }

    impl Fake {
        fn new(new: bool) -> Self {
            Self { new, dpi: 1600, rate: if new { 3 } else { 1 }, mode: BY_ITSELF, height: 2, busy: 0, asleep: false, out: VecDeque::new(), written: vec![] }
        }

        fn answer(&mut self, feature: u8, function: u8, p: &[u8]) -> Result<Vec<u8>, u8> {
            let [hi, lo] = self.dpi.to_be_bytes();
            if self.busy > 0 {
                self.busy -= 1;
                return Err(8);
            }
            Ok(match (self.new, feature, function) {
                (_, 0, 0) => vec![match (self.new, u16::from_be_bytes([p[0], p[1]])) {
                    (true, 0x2202) | (false, 0x2201) => 9,
                    (true, 0x8061) | (false, 0x8060) => 11,
                    (_, 0x8100) => 12,
                    _ => 0,
                }],
                (_, 12, 2) => vec![self.mode],
                (_, 12, 1) => {
                    self.written.push((12, p[0]));
                    self.mode = p[0];
                    vec![]
                }
                (false, 9, 1) => vec![0, 0, 100, 0xe0, 50, 0x63, 0x9c],
                (false, 9, 2) => vec![0, hi, lo, 3, 32],
                (false, 9, 3) | (true, 9, 6) => {
                    self.written.push((9, function));
                    self.dpi = u16::from_be_bytes([p[1], p[2]]);
                    if self.new {
                        assert_eq!((&p[1..3], p[5]), (&p[3..5], self.height), "both axes alike, and the height as it was");
                    }
                    vec![]
                }
                (true, 9, 1) => vec![0, 0, 3],
                (true, 9, 2) => {
                    let list = [0u16, 100, 0xe001, 200, 0xe002, 500, 0xe005, 1000, 0xe00a, 2000, 0xe014, 5000, 0xe032, 10_000, 0xe064, 32_000].map(u16::to_be_bytes).concat();
                    let page = list[2..].chunks(13).nth(usize::from(p[2])).unwrap_or_default();
                    [&p[..3], page].concat()
                }
                (true, 9, 5) => vec![0, hi, lo, 3, 32, hi, lo, 3, 32, self.height],
                (false, 11, 0) => vec![0b1000_1011],
                (false, 11, 1) | (true, 11, 2) => vec![self.rate],
                (true, 11, 1) => vec![0, 0b0111_1111],
                (false, 11, 2) | (true, 11, 3) => {
                    // The profile inside does not let anybody else choose it.
                    if self.mode != BY_COMPUTER {
                        return Err(5);
                    }
                    self.written.push((11, p[0]));
                    self.rate = p[0];
                    vec![]
                }
                _ => return Err(7),
            })
        }
    }

    impl Wire for &mut Fake {
        fn send(&mut self, m: &[u8]) -> Answer<()> {
            assert_eq!((m.len(), m[0], m[1]), (20, 0x11, 0xff));
            let (feature, code) = (m[2], m[3]);
            if self.asleep {
                self.out.push_back(vec![0x10, 1, 0x8f, feature, code, 9, 0]);
                return Ok(());
            }
            let answer = self.answer(feature, code >> 4, &m[4..]);
            // Movements, an answer for Linux and one that came late go before.
            self.out.push_back(vec![0x02, 0, 0, 1, 0, 1, 0, 0, 0]);
            self.out.push_back([&[0x11, 1, feature, code & 0xf0 | 1][..], &[0xee; 16]].concat());
            self.out.push_back([&[0x11, 1, feature, code.wrapping_sub(1)][..], &[0xdd; 16]].concat());
            let mut r = match answer {
                Ok(a) => [&[0x11, 1, feature, code][..], &a].concat(),
                Err(why) => vec![0x11, 1, 0xff, feature, code, why],
            };
            r.resize(20, 0);
            self.out.push_back(r);
            Ok(())
        }

        fn next(&mut self, m: &mut [u8; 64], _: Instant) -> Answer<usize> {
            let r = self.out.pop_front().ok_or(Problem::Away)?;
            m[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
    }

    fn look(f: &mut Fake) -> Answer<Seen> {
        Talk::new(f, true).look(&MODELS[1])
    }

    #[test]
    fn both_superlights_say_how_they_are() {
        let one = look(&mut Fake::new(false)).unwrap();
        assert_eq!((one.now, one.by_itself), (Choice { dpi: 1600, rate: 1000 }, true));
        assert_eq!(one.rates, [125, 250, 500, 1000]);
        assert_eq!((one.dpis.nearest(0), one.dpis.nearest(1620), one.dpis.nearest(60_000)), (Some(100), Some(1600), Some(25_500)));

        let two = look(&mut Fake::new(true)).unwrap();
        assert_eq!((two.now, two.by_itself), (Choice { dpi: 1600, rate: 1000 }, true));
        assert_eq!(two.rates, super::RATES);
        assert_eq!(two.dpis.0.last(), Some(&(10_000, 32_000, 100)), "the pages cut figures in two");
        assert_eq!((two.dpis.nearest(163), two.dpis.nearest(1604), two.dpis.nearest(60_000)), (Some(163), Some(1600), Some(32_000)));
    }

    #[test]
    fn what_is_chosen_stays() {
        for new in [false, true] {
            let mut f = Fake::new(new);
            let want = Choice { dpi: 800, rate: 500 };
            Talk::new(&mut f, true).put(want).unwrap();
            let seen = look(&mut f).unwrap();
            assert_eq!((seen.now, seen.by_itself), (want, false));
            // The mode goes first: without it the rate is refused.
            assert_eq!(f.written[0], (12, BY_COMPUTER));
            f.written.clear();
            Talk::new(&mut f, true).put(want).unwrap();
            assert!(f.written.is_empty(), "already that way, nothing is written");
            Talk::new(&mut f, true).let_go().unwrap();
            assert_eq!(f.mode, BY_ITSELF);
        }
    }

    #[test]
    fn what_can_go_wrong() {
        let mut f = Fake::new(true);
        f.busy = 2;
        assert!(look(&mut f).is_ok(), "busy is not no");
        f.asleep = true;
        assert_eq!(look(&mut f), Err(Problem::Away));
        f.asleep = false;
        f.mode = BY_COMPUTER;
        assert_eq!(Talk::new(&mut f, true).ask(11, 9, &[]), Err(Problem::Refused));
    }

    #[test]
    fn odd_lists() {
        assert_eq!(Steps::parse(&[]).nearest(800), None);
        assert_eq!(Steps::parse(&[0xe0, 50, 3, 32, 0]).nearest(800), None, "a step from nowhere");
        assert_eq!(Steps::parse(&[1, 144, 3, 32, 6, 64, 0, 0, 9, 9]).nearest(1000), Some(800));
        assert_eq!(Steps::parse(&[0, 100, 0xe0, 0, 0, 200]).nearest(150), Some(150));
    }

    #[test]
    fn finds_the_part_that_answers() {
        let d = tempfile::tempdir().unwrap();
        let put = |n: u8, id: &str, descriptor: &[u8]| {
            let dir = d.path().join(format!("sys/class/hidraw/hidraw{n}/device"));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("uevent"), format!("DRIVER=x\nHID_ID={id}\nHID_NAME=y\n")).unwrap();
            fs::write(dir.join("report_descriptor"), descriptor).unwrap();
        };
        put(0, "0003:0000046D:0000C54D", &[0x85, 0x11]); // the receiver
        put(1, "0003:0000046D:000040A9", &[1, 0x85, 0x10, 0x85, 0x11]);
        put(2, "0003:0000046D:0000C09B", &[0x85, 0x02]); // the cable, but not the one that answers
        put(3, "0003:0000046D:0000C09B", &[0x85, 0x11]);
        put(4, "0003:000005AC:000040A9", &[0x85, 0x11]);
        let all: Vec<_> = find_at(d.path()).into_iter().map(|m| (m.model.id, m.wireless, m.node.file_name().unwrap().to_str().unwrap().to_owned())).collect();
        assert_eq!(all, [("superlight-2", false, "hidraw3".into()), ("superlight-2", true, "hidraw1".into())]);
    }

    /// Whoever adds a model here has to add it there.
    #[test]
    fn udev_lets_talk_to_the_same_ones() {
        let rules = include_str!("../../../system/72-drg-mouse.rules");
        let mut there: Vec<&str> = rules.split("0003:046D:").skip(1).filter_map(|r| r.get(..4)).collect();
        let mut here: Vec<String> = MODELS.iter().flat_map(|m| [m.wireless, m.cable]).map(|n| format!("{n:04X}")).collect();
        there.sort_unstable();
        here.sort_unstable();
        assert_eq!(there, here);
    }

    #[test]
    fn the_battery_of_a_mouse_and_of_nothing_else() {
        let d = tempfile::tempdir().unwrap();
        let put = |name: &str, online: &str, axes: &str| {
            let dir = d.path().join("sys/class/power_supply").join(name);
            fs::create_dir_all(dir.join("device/input/input7/capabilities")).unwrap();
            for (f, t) in [("scope", "Device"), ("online", online), ("capacity", "83"), ("status", "Discharging"), ("device/input/input7/capabilities/rel", axes)] {
                fs::write(dir.join(f), format!("{t}\n")).unwrap();
            }
        };
        fs::create_dir_all(d.path().join("sys/class/power_supply/BAT0")).unwrap();
        put("hidpp_battery_0", "1", "0");
        put("hidpp_battery_1", "0", "1943");
        assert_eq!(battery_at(d.path()), None, "a keyboard, and a mouse that is off");
        put("hidpp_battery_1", "1", "1943");
        assert_eq!(battery_at(d.path()), Some(Charge { percent: 83, charging: false }));
    }
}

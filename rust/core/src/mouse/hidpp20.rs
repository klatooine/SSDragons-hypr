//! HID++ 2.0, the language of Logitech's mice, as Logitech and the people of Solaar and
//! libratbag have published it.

use std::{fmt::Write, process, thread, time::{Duration, Instant}};

use super::{Answer, Choice, Id, Problem, Protocol, RATES, Report, Seen, Steps, Wire};
use crate::hid::PATIENCE;

pub const HIDPP20: Protocol = Protocol {
    name: "hidpp20",
    // With the cable a mouse is several devices, and only one of them answers: the one with
    // the long messages, number 0x11.
    speaks: |descriptor| descriptor.windows(2).any(|w| w == [0x85, 0x11]),
    is_receiver: |id| id.maker == LOGITECH && (0xc500..0xc600).contains(&id.product),
    look: |wire, wireless, dpis| Talk::new(wire, wireless).look(dpis),
    put: |wire, wireless, want| Talk::new(wire, wireless).put(want),
    let_go: |wire| Talk::new(wire, false).let_go(),
    report: |wire, id| Talk::new(wire, !is_cable(id)).report(id),
    #[cfg(test)]
    replay: |answers| Some(Box::new(Replay::parse(answers)?)),
};

const LOGITECH: u16 = 0x046d;

/// Through a receiver they have another number, which begins with a 4.
const fn is_cable(id: Id) -> bool {
    id.product >= 0xc000
}

/// The features of HID++ that matter here. Each mouse has them under another number.
const DPI_ONE: u16 = 0x2201;
/// The one of the Superlight 2, which may have a DPI for each axis.
const DPI_TWO: u16 = 0x2202;
const RATE_ONE: u16 = 0x8060;
/// The one that goes over 1000 Hz.
const RATE_TWO: u16 = 0x8061;
const PROFILES: u16 = 0x8100;
/// Only for a report: the numbers of the mouse, and its name.
const NUMBERS: u16 = 0x0003;
const NAME: u16 = 0x0005;

/// Who decides, for `PROFILES`: the profile kept in the mouse or the computer.
const BY_ITSELF: u8 = 1;
const BY_COMPUTER: u8 = 2;

struct Talk<'a> {
    wire: &'a mut dyn Wire,
    /// It comes back in the answer. A different one each time, so that an answer that is late,
    /// or for another program, is not taken for this one.
    tag: u8,
    wireless: bool,
    /// Each question with its answer, for a report.
    said: Option<String>,
}

impl<'a> Talk<'a> {
    fn new(wire: &'a mut dyn Wire, wireless: bool) -> Self {
        Self { wire, tag: process::id() as u8, wireless, said: None }
    }

    fn ask(&mut self, feature: u8, function: u8, what: &[u8]) -> Answer<[u8; 16]> {
        /// "I am busy."
        const BUSY: u8 = 8;
        for _ in 0..4 {
            let answer = self.ask_once(feature, function, what)?;
            if let Some(said) = &mut self.said {
                let hex = |b: &[u8]| b.iter().map(|b| format!("{b:02x}")).collect::<String>();
                let answer = answer.map_or_else(|why| format!("no {why}"), |a| hex(&a));
                writeln!(said, "{feature:02x} {function:x} {} = {answer}", hex(what)).expect("writing to a String cannot fail");
            }
            match answer {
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

    /// `dpis`: what its file says, for one that does not tell.
    fn look(&mut self, dpis: Option<&Steps>) -> Answer<Seen> {
        let (dpi, rate) = (self.either(DPI_TWO, DPI_ONE)?, self.either(RATE_TWO, RATE_ONE)?);
        let now = Choice { dpi: self.dpi(dpi)?.0, rate: self.rate(rate)? };
        let by_itself = match self.number(PROFILES)? {
            Some(p) => self.ask(p, 2, &[])?[0] != BY_COMPUTER,
            None => false,
        };
        let dpis = match dpis {
            Some(d) => d.clone(),
            None => self.dpis(dpi)?,
        };
        Ok(Seen { now, by_itself, dpis, rates: self.rates(rate)? })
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

    /// Everything that it says of itself. It only asks.
    fn report(&mut self, id: Id) -> Answer<Report> {
        /// What it may say that it is.
        const MOUSE: u8 = 3;
        const TRACKBALL: u8 = 5;
        self.said = Some(String::new());
        let mut name = String::new();
        if let Some(n) = self.number(NAME)? {
            // A keyboard goes no further.
            if !matches!(self.ask(n, 2, &[])?[0], MOUSE | TRACKBALL) {
                return Err(Problem::Refused);
            }
            let long = self.ask(n, 0, &[])?[0].min(64);
            while name.len() < usize::from(long) {
                let part = self.ask(n, 1, &[name.len() as u8])?;
                let part: String = part.iter().take(usize::from(long) - name.len()).take_while(|b| b.is_ascii_graphic() || **b == b' ').map(|b| char::from(*b)).collect();
                if part.is_empty() {
                    break;
                }
                name += &part;
            }
        }
        let buttons = match self.number(PROFILES)? {
            Some(p) => self.ask(p, 0, &[])?[5],
            None => 0,
        };
        let seen = self.look(None);
        let answers = self.said.take().unwrap_or_default();
        // Not written down: here it also says its serial number.
        let (mut wireless, mut cable) = if is_cable(id) { (None, Some(id)) } else { (Some(id), None) };
        if let Some(n) = self.number(NUMBERS)? {
            let a = self.ask(n, 0, &[])?;
            // One for each way it has of talking: two of Bluetooth, the receiver and the cable.
            let mut numbers = a[7..13].as_chunks::<2>().0.iter().map(|b| u16::from_be_bytes(*b));
            for way in 0..4 {
                if a[6] >> way & 1 == 1 && let Some(product) = numbers.next().filter(|p| *p != 0) {
                    match way {
                        2 => wireless = wireless.or(Some(Id { maker: id.maker, product })),
                        3 => cable = cable.or(Some(Id { maker: id.maker, product })),
                        _ => {}
                    }
                }
            }
        }
        Ok(Report { protocol: "hidpp20".to_owned(), name, wireless, cable, buttons, seen: seen.is_ok(), answers })
    }
}

/// An answer, or the number of an error.
#[cfg(test)]
type Said = Result<Vec<u8>, u8>;

/// A mouse that only knows what another one said.
#[cfg(test)]
struct Replay {
    said: Vec<(Vec<u8>, Said)>,
    out: Option<Vec<u8>>,
}

#[cfg(test)]
fn bytes(hex: &str) -> Option<Vec<u8>> {
    hex.as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect()
}

/// What is not said is zero.
#[cfg(test)]
fn full(mut b: Vec<u8>, size: usize) -> Vec<u8> {
    b.resize(size, 0);
    b
}

#[cfg(test)]
impl Replay {
    fn parse(text: &str) -> Option<Self> {
        let line = |l: &str| {
            let (asked, answer) = l.split_once(" = ")?;
            let mut parts = asked.split(' ');
            let (feature, function) = (u8::from_str_radix(parts.next()?, 16).ok()?, u8::from_str_radix(parts.next()?, 16).ok().filter(|f| *f < 16)?);
            let asked = full([&[feature, function][..], &bytes(parts.next()?)?].concat(), 18);
            Some((asked, match answer.strip_prefix("no ") {
                Some(why) => Err(why.parse().ok()?),
                None => Ok(full(bytes(answer)?, 16)),
            }))
        };
        Some(Self { said: text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(line).collect::<Option<_>>()?, out: None })
    }
}

#[cfg(test)]
impl Wire for Replay {
    fn send(&mut self, m: &[u8]) -> Answer<()> {
        let asked = [&[m[2], m[3] >> 4][..], &m[4..]].concat();
        // Busy, it was asked again.
        let answer = self.said.iter().rfind(|(q, _)| *q == asked).map_or(&Err(7), |(_, a)| a);
        self.out = Some(match answer {
            Ok(a) => [&[0x11, 1, m[2], m[3]][..], a].concat(),
            Err(why) => full(vec![0x11, 1, 0xff, m[2], m[3], *why], 20),
        });
        Ok(())
    }

    fn next(&mut self, m: &mut [u8; 64], _: Instant) -> Answer<usize> {
        let r = self.out.take().ok_or(Problem::Away)?;
        m[..r.len()].copy_from_slice(&r);
        Ok(r.len())
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::VecDeque, time::Instant};

    use super::{Answer, BY_COMPUTER, BY_ITSELF, Choice, HIDPP20, Id, Problem, Seen, Talk, Wire};

    const NAME: &str = "PRO X SUPERLIGHT 2";

    /// A mouse as the two models are, by what their owners published of them.
    struct Fake {
        new: bool,
        dpi: u16,
        rate: u8,
        mode: u8,
        height: u8,
        busy: u8,
        asleep: bool,
        kind: u8,
        out: VecDeque<Vec<u8>>,
        /// The ones that change something.
        written: Vec<(u8, u8)>,
    }

    impl Fake {
        fn new(new: bool) -> Self {
            Self { new, dpi: 1600, rate: if new { 3 } else { 1 }, mode: BY_ITSELF, height: 2, busy: 0, asleep: false, kind: 3, out: VecDeque::new(), written: vec![] }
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
                    (_, 0x0005) => 3,
                    (true, 0x0003) => 4,
                    _ => 0,
                }],
                (_, 12, 0) => vec![1, 4, 1, 5, 1, 5],
                (_, 12, 2) => vec![self.mode],
                (_, 3, 0) => vec![NAME.len() as u8],
                (_, 3, 1) => NAME.as_bytes()[usize::from(p[0])..].iter().take(16).copied().collect(),
                (_, 3, 2) => vec![self.kind],
                // Its serial number, and how it can be connected: receiver and cable.
                (_, 4, 0) => vec![3, 0xde, 0xad, 0xbe, 0xef, 0, 0b1100, 0x40, 0xa9, 0xc0, 0x9b],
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

    impl Wire for Fake {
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
        Talk::new(f, true).look(None)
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
        assert_eq!(two.dpis.ends(), Some((100, 32_000)), "the pages cut figures in two");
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
    fn a_report_can_be_played_again() {
        let ids = |r: &super::Report| (r.wireless.map(|i| i.to_string()), r.cable.map(|i| i.to_string()));
        let radio = Id::parse("046d:40a9").unwrap();
        for new in [false, true] {
            let mut f = Fake::new(new);
            f.busy = 1;
            let r = (HIDPP20.report)(&mut f, radio).unwrap();
            assert!(f.written.is_empty(), "it only asks");
            assert_eq!((r.name.as_str(), r.buttons, r.seen), (NAME, 5, true));
            // The old one does not say its other number.
            assert_eq!(ids(&r), (Some("046d:40a9".into()), new.then(|| "046d:c09b".into())));
            assert!(!r.answers.contains("deadbeef"), "its serial number is nobody's business");
            let mut again = (HIDPP20.replay)(&r.answers).unwrap();
            assert_eq!((HIDPP20.look)(&mut *again, true, None), look(&mut f));
        }
        let mut keyboard = Fake::new(true);
        keyboard.kind = 0;
        assert!((HIDPP20.report)(&mut keyboard, radio).is_err());
        assert!((HIDPP20.replay)("nonsense").is_none());
    }
}

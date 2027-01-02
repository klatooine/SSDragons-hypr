//! The lights of the computer (RGB), through OpenRGB, which runs apart as a service.
//!
//! This is a small client of its own, written from the description of the protocol: OpenRGB is
//! GPL, and its code cannot be copied here. Version 3 of the protocol, which every OpenRGB since
//! 0.7 speaks, has all that is needed.

use std::{
    collections::{BTreeMap, VecDeque},
    io::{self, ErrorKind, Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpStream},
    path::Path,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use serde::Deserialize;

use crate::{settings::Prefs, theme::{Color, Theme}};

/// The usual one of OpenRGB, so that its own window finds the service too.
const PORT: u16 = 6742;
const VERSION: u32 = 3;
const PATIENCE: Duration = Duration::from_secs(5);
/// Much more than the description of any device.
const LARGEST: usize = 4 << 20;
/// drg puts it there with OpenRGB.
pub const SERVICE: &str = "/etc/systemd/system/drg-lights.service";

const COUNT: u32 = 0;
const DATA: u32 = 1;
const PROTOCOL: u32 = 40;
const NAME: u32 = 50;
const LIST_CHANGED: u32 = 100;
const RESIZE: u32 = 1000;
const UPDATE_LEDS: u32 = 1050;
const UPDATE_MODE: u32 = 1101;

/// The memory is left out: its lights share a wire with the chip that holds its XMP profile, and
/// OpenRGB has an open report of that chip getting corrupted with DDR5.
const MEMORY: i32 = 1;

pub fn is_installed() -> bool {
    Path::new(SERVICE).exists()
}

/// What something shines with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub enum Glow {
    #[default]
    Theme,
    Off,
    One(Color),
}

impl TryFrom<String> for Glow {
    type Error = String;

    fn try_from(s: String) -> Result<Self, String> {
        match s.as_str() {
            "theme" => Ok(Self::Theme),
            "off" => Ok(Self::Off),
            _ => Color::try_from(s.clone()).map(|c| Self::One(c.with_alpha(255))).map_err(|_| format!("lights: \"{s}\" is not theme, off or a color such as #22dcf5.")),
        }
    }
}

impl Glow {
    pub fn word(self) -> String {
        match self {
            Self::Theme => "theme".into(),
            Self::Off => "off".into(),
            Self::One(c) => format!("#{}", c.hex()),
        }
    }
}

/// All that decides how the lights are.
#[derive(Debug, Clone, PartialEq)]
pub struct Wish {
    all: Glow,
    parts: BTreeMap<String, Glow>,
    sizes: BTreeMap<String, u32>,
    brightness: u8,
    off_locked: bool,
    off_asleep: bool,
    /// From one to the other along each strip.
    theme: [Color; 2],
}

impl Wish {
    pub fn new(a: &Prefs, t: &Theme) -> Self {
        Self {
            all: a.lights,
            parts: a.light_parts.clone(),
            sizes: a.light_sizes.clone(),
            brightness: a.lights_brightness,
            off_locked: a.lights_off_locked,
            off_asleep: a.lights_off_asleep,
            theme: [t.colors.accent, t.colors.second],
        }
    }

    /// The color at each place, from 0 to 1. `None`: off.
    fn color(&self, part: &str, at: f32) -> Option<u32> {
        let [r, g, b] = match self.parts.get(part).copied().unwrap_or(self.all) {
            Glow::Off => return None,
            Glow::One(c) => [c.r, c.g, c.b].map(f32::from),
            Glow::Theme => {
                let [a, b] = self.theme.map(|c| [c.r, c.g, c.b].map(f32::from));
                [0, 1, 2].map(|n| a[n] + (b[n] - a[n]) * at)
            }
        }
        .map(|v| (v * f32::from(self.brightness) / 100.0).round() as u32);
        Some(r | g << 8 | b << 16)
    }
}

// ── What OpenRGB says of each device ──

#[derive(Debug, Clone, PartialEq)]
struct Mode {
    name: String,
    value: i32,
    flags: u32,
    /// Speed and brightness, the least and the most of each.
    ends: [u32; 4],
    /// The least and the most colors.
    colors_ends: [u32; 2],
    speed: u32,
    brightness: u32,
    direction: u32,
    /// Where its colors come from: 1, one for each light; 2, a few for the whole mode.
    color_mode: u32,
    colors: Vec<u32>,
}

const HAS_BRIGHTNESS: u32 = 1 << 4;
const EACH_LIGHT: u32 = 1 << 5;
const WHOLE_MODE: u32 = 1 << 6;
/// Each change is written in its memory, which wears out.
const SAVES: u32 = 1 << 9;

/// Something with lights in a row, or a connector for them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zone {
    pub name: String,
    pub least: u32,
    pub most: u32,
    pub count: u32,
}

impl Zone {
    /// A connector of the board does not know how many lights are plugged into it.
    pub fn is_open(&self) -> bool {
        self.least != self.most
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// As OpenRGB counts them.
    index: u32,
    /// With a number, if there are several alike.
    pub name: String,
    kind: i32,
    modes: Vec<Mode>,
    pub zones: Vec<Zone>,
    lights: usize,
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (now, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(now)
    }

    fn u16(&mut self) -> Option<usize> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?).into())
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn text(&mut self) -> Option<String> {
        let n = self.u16()?;
        Some(String::from_utf8_lossy(self.take(n)?).trim_end_matches('\0').trim().to_owned())
    }

    fn u32s(&mut self) -> Option<Vec<u32>> {
        let n = self.u16()?;
        Some(self.take(n * 4)?.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect())
    }

    fn mode(&mut self) -> Option<Mode> {
        Some(Mode {
            name: self.text()?,
            value: self.u32()?.cast_signed(),
            flags: self.u32()?,
            ends: [self.u32()?, self.u32()?, self.u32()?, self.u32()?],
            colors_ends: [self.u32()?, self.u32()?],
            speed: self.u32()?,
            brightness: self.u32()?,
            direction: self.u32()?,
            color_mode: self.u32()?,
            colors: self.u32s()?,
        })
    }

    fn zone(&mut self) -> Option<Zone> {
        let name = self.text()?;
        self.u32()?;
        let (least, most, count) = (self.u32()?, self.u32()?, self.u32()?);
        // How its lights are laid out.
        let map = self.u16()?;
        self.take(map)?;
        Some(Zone { name, least, most, count })
    }

    fn part(&mut self, index: u32) -> Option<Part> {
        self.u32()?;
        let kind = self.u32()?.cast_signed();
        let name = self.text()?;
        // Who makes it, what it is, its version, its serial number and where it is plugged in.
        for _ in 0..5 {
            self.text()?;
        }
        let modes = self.u16()?;
        self.u32()?;
        let modes = (0..modes).map(|_| self.mode()).collect::<Option<_>>()?;
        let zones = self.u16()?;
        let zones = (0..zones).map(|_| self.zone()).collect::<Option<_>>()?;
        Some(Part { index, name, kind, modes, zones, lights: self.u16()? })
    }
}

fn text(out: &mut Vec<u8>, t: &str) {
    out.extend((t.len() as u16 + 1).to_le_bytes());
    out.extend(t.bytes());
    out.push(0);
}

/// As in the protocol: first its own size, and the colors with how many they are.
fn sized(body: Vec<u8>) -> Vec<u8> {
    let mut all = (body.len() as u32 + 4).to_le_bytes().to_vec();
    all.extend(body);
    all
}

fn colors(out: &mut Vec<u8>, all: &[u32]) {
    out.extend((all.len() as u16).to_le_bytes());
    out.extend(all.iter().flat_map(|c| c.to_le_bytes()));
}

impl Mode {
    fn write(&self, n: usize) -> Vec<u8> {
        let mut out = (n as u32).to_le_bytes().to_vec();
        text(&mut out, &self.name);
        out.extend(self.value.to_le_bytes());
        let [a, b, c, d] = self.ends;
        let [e, f] = self.colors_ends;
        out.extend([self.flags, a, b, c, d, e, f, self.speed, self.brightness, self.direction, self.color_mode].iter().flat_map(|n| n.to_le_bytes()));
        colors(&mut out, &self.colors);
        sized(out)
    }
}

/// What has to be sent to a part: the mode and, if each light has its own, the colors.
#[derive(Debug, Clone, PartialEq)]
struct Plan {
    mode: Vec<u8>,
    lights: Option<Vec<u8>>,
}

impl Part {
    /// The modes that stay still with the colors that they are given, the best first. One that
    /// writes each change in its memory is only for when there is no other.
    fn still(&self) -> Option<(usize, &Mode)> {
        let all = self.modes.iter().enumerate().filter(|(_, m)| m.flags & (EACH_LIGHT | WHOLE_MODE) != 0);
        let place = |m: &Mode| ["Direct", "Custom", "Static"].iter().position(|n| m.name.eq_ignore_ascii_case(n));
        all.filter_map(|(n, m)| Some(((m.flags & SAVES != 0, place(m)?), (n, m)))).min_by_key(|(k, _)| *k).map(|(_, m)| m)
    }

    fn plan(&self, w: &Wish, dark: bool) -> Option<Plan> {
        let color = |at: f32| if dark { None } else { w.color(&self.name, at) };
        let Some((n, mode)) = self.still() else {
            // It only has effects of its own: at least it can be off.
            let (n, mode) = self.modes.iter().enumerate().find(|(_, m)| m.name.eq_ignore_ascii_case("off"))?;
            return color(0.0).is_none().then(|| Plan { mode: mode.write(n), lights: None });
        };
        let color = |at: f32| color(at).unwrap_or(0);
        let spread = |n: usize| (0..n).map(move |x| if n > 1 { x as f32 / (n - 1) as f32 } else { 0.0 });
        let mut mode = mode.clone();
        if mode.flags & HAS_BRIGHTNESS != 0 {
            mode.brightness = mode.ends[3];
        }
        let each = mode.flags & EACH_LIGHT != 0;
        mode.color_mode = if each { 1 } else { 2 };
        if !each {
            let n = mode.colors.len().clamp(mode.colors_ends[0].min(64) as usize, mode.colors_ends[1].clamp(1, 64) as usize);
            mode.colors = spread(n).map(color).collect();
        }
        let lights = each.then(|| {
            let mut all: Vec<u32> = self.zones.iter().flat_map(|z| spread((z.count as usize).min(self.lights)).map(color)).collect();
            all.resize(self.lights, color(0.0));
            let mut out = Vec::new();
            colors(&mut out, &all);
            sized(out)
        });
        Some(Plan { mode: mode.write(n), lights })
    }

    /// By this name its size is kept in the settings.
    pub fn zone_key(&self, zone: &Zone) -> String {
        format!("{} / {}", self.name, zone.name)
    }
}

// ── The conversation ──

/// What reaches the one that takes care of the lights.
pub enum Event {
    /// Of which connection it is, and which packet.
    Packet(u32, u32, Vec<u8>),
    Closed(u32),
    Wish(Box<Wish>),
    /// The screen has just been locked.
    Locked,
    /// It is about to sleep or to turn off, and waits for the answer for a moment.
    Asleep(Sender<()>),
    Awake,
}

pub struct Lights {
    /// What a connection that is over left behind is not for the next one.
    turn: u32,
    to: Sender<Event>,
    out: TcpStream,
    inbox: Receiver<Event>,
    /// What arrived while waiting for something else.
    later: VecDeque<Event>,
    pub parts: Vec<Part>,
    /// The last that each one was told, by its place in OpenRGB.
    told: BTreeMap<u32, Plan>,
}

fn read(mut from: TcpStream, turn: u32, to: &Sender<Event>) {
    let mut packet = || -> io::Result<(u32, Vec<u8>)> {
        let mut head = [0; 16];
        from.read_exact(&mut head)?;
        let n = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let size = n(12) as usize;
        if &head[..4] != b"ORGB" || size > LARGEST {
            return Err(ErrorKind::InvalidData.into());
        }
        let mut data = vec![0; size];
        from.read_exact(&mut data)?;
        Ok((n(8), data))
    };
    while let Ok((id, data)) = packet() {
        if to.send(Event::Packet(turn, id, data)).is_err() {
            return;
        }
    }
    let _ = to.send(Event::Closed(turn));
}

impl Drop for Lights {
    fn drop(&mut self) {
        // So that the thread that reads ends too.
        let _ = self.out.shutdown(Shutdown::Both);
    }
}

impl Lights {
    /// The one that listens is given back if nobody answers.
    pub fn open(inbox: Receiver<Event>, to: Sender<Event>) -> Result<Self, Receiver<Event>> {
        Self::open_at(PORT, inbox, to)
    }

    fn open_at(port: u16, inbox: Receiver<Event>, to: Sender<Event>) -> Result<Self, Receiver<Event>> {
        static TURNS: AtomicU32 = AtomicU32::new(0);
        let turn = TURNS.fetch_add(1, Ordering::Relaxed);
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let Ok((out, back)) = TcpStream::connect_timeout(&address, PATIENCE).and_then(|s| Ok((s.try_clone()?, s))) else { return Err(inbox) };
        let _ = (out.set_nodelay(true), out.set_write_timeout(Some(PATIENCE)));
        let reader = to.clone();
        thread::spawn(move || read(back, turn, &reader));
        let mut l = Self { turn, to, out, inbox, later: VecDeque::new(), parts: Vec::new(), told: BTreeMap::new() };
        let hello = l.ask(PROTOCOL, 0, &VERSION.to_le_bytes()).and_then(|v| Reader(&v).u32()).is_some_and(|v| v >= VERSION);
        if hello && l.send(NAME, 0, b"drg\0").is_ok() && l.look().is_some() { Ok(l) } else { Err(l.into_inbox()) }
    }

    /// With what was waiting for later.
    pub fn into_inbox(mut self) -> Receiver<Event> {
        let _ = self.out.shutdown(Shutdown::Both);
        for e in self.later.drain(..).filter(|e| !matches!(e, Event::Packet(..) | Event::Closed(_))) {
            let _ = self.to.send(e);
        }
        std::mem::replace(&mut self.inbox, channel().1)
    }

    fn send(&mut self, id: u32, device: u32, data: &[u8]) -> io::Result<()> {
        let mut all = b"ORGB".to_vec();
        all.extend([device, id, data.len() as u32].iter().flat_map(|n| n.to_le_bytes()));
        all.extend(data);
        self.out.write_all(&all)
    }

    fn ask(&mut self, id: u32, device: u32, data: &[u8]) -> Option<Vec<u8>> {
        self.send(id, device, data).ok()?;
        let until = Instant::now() + PATIENCE;
        loop {
            match self.inbox.recv_timeout(until.saturating_duration_since(Instant::now())).ok()? {
                Event::Packet(turn, i, data) if (turn, i) == (self.turn, id) => return Some(data),
                Event::Closed(turn) if turn == self.turn => return None,
                Event::Closed(_) => {}
                e => self.later.push_back(e),
            }
        }
    }

    /// Which parts there are. `None`: it does not answer.
    pub fn look(&mut self) -> Option<()> {
        let count = self.ask(COUNT, 0, &[]).and_then(|d| Reader(&d).u32())?;
        let mut all: Vec<Part> = Vec::new();
        for n in 0..count.min(256) {
            let data = self.ask(DATA, n, &VERSION.to_le_bytes())?;
            // One that is not understood does not hide the rest.
            let Some(mut part) = Reader(&data).part(n).filter(|p| p.kind != MEMORY) else { continue };
            let alike = all.iter().filter(|p| p.name == part.name || p.name.strip_prefix(&part.name).is_some_and(|r| r.strip_prefix(' ').is_some_and(|n| n.parse::<u32>().is_ok()))).count();
            if alike > 0 {
                part.name = format!("{} {}", part.name, alike + 1);
            }
            all.push(part);
        }
        self.parts = all;
        self.told.clear();
        Some(())
    }

    /// Sends what changes. `None`: it is gone.
    pub fn show(&mut self, w: &Wish, dark: bool) -> Option<()> {
        let mut resized = false;
        for p in self.parts.clone() {
            for (n, z) in p.zones.iter().enumerate().filter(|(_, z)| z.is_open()) {
                if let Some(size) = w.sizes.get(&p.zone_key(z)).map(|s| (*s).clamp(z.least, z.most)).filter(|s| *s != z.count) {
                    self.send(RESIZE, p.index, &[n as u32, size].map(u32::to_le_bytes).concat()).ok()?;
                    resized = true;
                }
            }
        }
        if resized {
            self.look()?;
        }
        for p in self.parts.clone() {
            let Some(plan) = p.plan(w, dark) else { continue };
            let before = self.told.get(&p.index);
            if before == Some(&plan) {
                continue;
            }
            if before.is_none_or(|b| b.mode != plan.mode) {
                self.send(UPDATE_MODE, p.index, &plan.mode).ok()?;
            }
            if let Some(lights) = &plan.lights {
                self.send(UPDATE_LEDS, p.index, lights).ok()?;
            }
            self.told.insert(p.index, plan);
        }
        Some(())
    }

    /// The parts may have gone back to what they had, as after sleeping.
    pub fn forget(&mut self) {
        self.told.clear();
    }

    /// OpenRGB has found something else, or is still looking.
    pub fn is_new_list(&self, e: &Event) -> bool {
        matches!(e, Event::Packet(turn, LIST_CHANGED, _) if *turn == self.turn)
    }

    pub fn is_over(&self, e: &Event) -> bool {
        matches!(e, Event::Closed(turn) if *turn == self.turn)
    }

    pub fn wait(&mut self, how_long: Option<Duration>) -> Result<Event, RecvTimeoutError> {
        if let Some(e) = self.later.pop_front() {
            return Ok(e);
        }
        match how_long {
            Some(d) => self.inbox.recv_timeout(d),
            None => self.inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
        }
    }
}

impl Wish {
    pub fn is_dark(&self, locked: bool, asleep: bool) -> bool {
        locked && self.off_locked || asleep && self.off_asleep
    }
}

/// For the terminal: what there is.
pub fn parts() -> Option<Vec<Part>> {
    let (to, inbox) = channel();
    Lights::open(inbox, to).ok().map(|mut l| std::mem::take(&mut l.parts))
}

#[cfg(test)]
mod tests {
    use std::{io::{Read, Write}, net::TcpListener};

    use super::*;

    const RED: Color = Color { r: 255, g: 0, b: 0, a: 255 };
    const BLUE: Color = Color { r: 0, g: 0, b: 255, a: 255 };

    fn mode(name: &str, flags: u32) -> Mode {
        Mode { name: name.into(), value: 7, flags, ends: [0, 9, 1, 4], colors_ends: [1, 2], speed: 3, brightness: 1, direction: 0, color_mode: 3, colors: vec![5] }
    }

    fn wish() -> Wish {
        Wish { all: Glow::Theme, parts: BTreeMap::new(), sizes: BTreeMap::new(), brightness: 100, off_locked: true, off_asleep: false, theme: [RED, BLUE] }
    }

    fn part(modes: Vec<Mode>, zones: &[u32]) -> Part {
        let zones: Vec<Zone> = zones.iter().map(|n| Zone { name: "Z".into(), least: *n, most: *n, count: *n }).collect();
        Part { index: 0, name: "Board".into(), kind: 0, modes, lights: zones.iter().map(|z| z.count as usize).sum(), zones }
    }

    /// As OpenRGB describes it.
    fn described(name: &str, kind: u32, zones: &[(&str, u32, u32, u32)]) -> Vec<u8> {
        let mut b = kind.to_le_bytes().to_vec();
        for t in [name, "Maker", "", "1", "serial", "HID"] {
            text(&mut b, t);
        }
        b.extend(2u16.to_le_bytes());
        b.extend(0u32.to_le_bytes());
        b.extend(&mode("Rainbow", 1).write(0)[8..]);
        b.extend(&mode("Direct", EACH_LIGHT).write(0)[8..]);
        b.extend((zones.len() as u16).to_le_bytes());
        for (name, least, most, count) in zones {
            text(&mut b, name);
            b.extend([1, *least, *most, *count].iter().flat_map(|n| n.to_le_bytes()));
            // One of them with a map of its lights.
            b.extend(if *name == "Keys" { [12u16.to_le_bytes().to_vec(), vec![1; 12]].concat() } else { vec![0, 0] });
        }
        b.extend((zones.iter().map(|z| z.3).sum::<u32>() as u16).to_le_bytes());
        sized(b)
    }

    #[test]
    fn what_it_shines_with() {
        let read = |s: &str| Glow::try_from(s.to_owned());
        assert_eq!((read("theme"), read("off"), read("#ff0000")), (Ok(Glow::Theme), Ok(Glow::Off), Ok(Glow::One(RED))));
        assert!(read("red").is_err() && read("").is_err());
        assert!([Glow::Theme, Glow::Off, Glow::One(BLUE)].iter().all(|g| read(&g.word()) == Ok(*g)));
        let w = Wish { parts: [("Card".to_owned(), Glow::Off)].into(), brightness: 50, ..wish() };
        assert_eq!((w.color("Board", 0.0), w.color("Board", 1.0), w.color("Card", 0.0)), (Some(0x80), Some(0x80_00_00), None));
        assert_eq!([(false, false), (true, false), (false, true)].map(|(l, a)| w.is_dark(l, a)), [false, true, false]);
    }

    #[test]
    fn the_best_mode() {
        let name = |modes: Vec<Mode>| part(modes, &[1]).still().map(|(_, m)| m.name.clone());
        let (rainbow, fixed, direct) = (mode("Rainbow", WHOLE_MODE), mode("Static", WHOLE_MODE), mode("Direct", EACH_LIGHT));
        assert_eq!(name(vec![rainbow.clone(), fixed.clone(), direct]).as_deref(), Some("Direct"));
        // The one that writes each change in its memory, only if there is no other.
        let saves = mode("Direct", EACH_LIGHT | SAVES);
        assert_eq!(name(vec![saves.clone(), fixed]).as_deref(), Some("Static"));
        assert_eq!(name(vec![saves]).as_deref(), Some("Direct"));
        assert_eq!(name(vec![rainbow.clone()]), None);
        // Without a color of its own, it can only be off.
        let p = part(vec![rainbow, mode("Off", 0)], &[1]);
        assert!(p.plan(&wish(), false).is_none() && p.plan(&wish(), true).is_some());
    }

    #[test]
    fn a_color_for_each_light() {
        let of = |p: Part, dark| p.plan(&wish(), dark).unwrap();
        let p = part(vec![mode("Direct", EACH_LIGHT | HAS_BRIGHTNESS)], &[3, 1]);
        let lights = of(p.clone(), false).lights.unwrap();
        assert_eq!(Reader(&lights[4..]).u32s().unwrap(), [0xff, 0x80_00_80, 0xff_00_00, 0xff], "each zone begins again");
        assert_eq!(Reader(&lights).u32().unwrap() as usize, lights.len());
        let sent = Reader(&of(p.clone(), false).mode[8..]).mode().unwrap();
        assert_eq!((sent.color_mode, sent.brightness, sent.speed), (1, 4, 3));
        assert!(Reader(&of(p, true).lights.unwrap()[4..]).u32s().unwrap().iter().all(|c| *c == 0));
        // With the colors of the mode, as many as it takes.
        let plan = of(part(vec![mode("Static", WHOLE_MODE)], &[3]), false);
        let sent = Reader(&plan.mode[8..]).mode().unwrap();
        assert_eq!((sent.color_mode, sent.colors, plan.lights), (2, vec![0xff], None));
    }

    /// From the first hello to the colors, with one that answers as OpenRGB does.
    #[test]
    fn a_conversation() {
        let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = server.local_addr().unwrap().port();
        let (told, tell) = channel();
        thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            let mut size = 0;
            loop {
                let mut head = [0; 16];
                if s.read_exact(&mut head).is_err() {
                    return;
                }
                let n = |at: usize| u32::from_le_bytes(head[at..at + 4].try_into().unwrap());
                let (device, id) = (n(4), n(8));
                let mut data = vec![0; n(12) as usize];
                s.read_exact(&mut data).unwrap();
                let answer = match id {
                    PROTOCOL => 6u32.to_le_bytes().to_vec(),
                    COUNT => 4u32.to_le_bytes().to_vec(),
                    DATA => match device {
                        0 => described("Board", 0, &[("Header", 0, 20, size), ("Keys", 2, 2, 2)]),
                        1 => described("Memory", 1, &[("x", 1, 1, 1)]),
                        _ => described("Fan", 3, &[("x", 1, 1, 1)]),
                    },
                    _ => {
                        if id == RESIZE {
                            size = u32::from_le_bytes(data[4..].try_into().unwrap());
                        }
                        told.send((device, id, data)).unwrap();
                        continue;
                    }
                };
                // Something nobody asked for, in between.
                for (id, data) in [(LIST_CHANGED, Vec::new()), (id, answer)] {
                    s.write_all(&[b"ORGB".to_vec(), [device, id, data.len() as u32].map(u32::to_le_bytes).concat(), data].concat()).unwrap();
                }
            }
        });
        let (to, inbox) = channel();
        let Ok(mut l) = Lights::open_at(port, inbox, to.clone()) else { panic!("it does not open") };
        assert_eq!(l.parts.iter().map(|p| (p.index, p.name.as_str())).collect::<Vec<_>>(), [(0, "Board"), (2, "Fan"), (3, "Fan 2")], "without the memory");
        assert!(l.parts[0].zones[0].is_open() && !l.parts[0].zones[1].is_open());
        let e = l.wait(Some(Duration::ZERO)).unwrap();
        assert!(l.is_new_list(&e));

        let w = Wish { sizes: [("Board / Header".to_owned(), 9)].into(), ..wish() };
        l.show(&w, false).unwrap();
        assert_eq!(l.parts[0].zones[0].count, 9);
        let all: Vec<(u32, u32, Vec<u8>)> = (0..8).map(|_| tell.recv_timeout(PATIENCE).unwrap()).collect();
        assert_eq!(all.iter().map(|(d, id, _)| (*d, *id)).collect::<Vec<_>>(), [(0, NAME), (0, RESIZE), (0, UPDATE_MODE), (0, UPDATE_LEDS), (2, UPDATE_MODE), (2, UPDATE_LEDS), (3, UPDATE_MODE), (3, UPDATE_LEDS)]);
        assert_eq!(Reader(&all[3].2[4..]).u32s().unwrap().len(), 11);
        // The same again is not sent; off, only the colors.
        l.show(&w, false).unwrap();
        l.show(&w, true).unwrap();
        assert_eq!(tell.recv_timeout(PATIENCE).map(|(d, id, _)| (d, id)), Ok((0, UPDATE_LEDS)));

        // What is asked while it closes is for the next one.
        l.later.push_back(Event::Locked);
        let inbox = l.into_inbox();
        assert!(inbox.iter().any(|e| matches!(e, Event::Locked)));
        drop(to);
    }

    #[test]
    fn broken_answers() {
        let whole = described("Board", 0, &[("Keys", 2, 2, 2)]);
        assert!(Reader(&whole).part(0).is_some());
        assert!((0..whole.len()).all(|n| Reader(&whole[..n]).part(0).is_none()));
    }
}

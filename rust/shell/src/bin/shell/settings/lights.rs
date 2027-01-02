//! Settings, Lights: what the lights of the computer (RGB) shine with.

use std::ops::RangeInclusive;

use drg_core::{
    i18n::{t, tf},
    lights::{Glow, Part},
    settings as prefs,
    theme::Color,
};
use iced::{
    Alignment::Center,
    Length, Task,
    widget::{Space, column, container, operation, row},
};
use shell::{
    lights::Now,
    look::{CONTROL, SMALL, color},
};

use super::{Opt, at, card, choices, inset, missing, note, send, slider, told_switch, whole};
use crate::{
    Message, Piece, Setting, Shell,
    panels::{entry, gap},
};

/// Of light, not of paint: the brightest of each.
const COLORS: [(u8, u8, u8); 9] = [(255, 0, 0), (255, 80, 0), (255, 180, 0), (0, 255, 40), (0, 229, 255), (20, 60, 255), (140, 20, 255), (255, 30, 140), (255, 255, 255)];
/// In the picture at the top.
const DRAWN: u8 = 14;
/// What the buttons add to how many lights there are.
const STEPS: [i64; 4] = [-10, -1, 1, 10];

#[derive(Default)]
pub struct State {
    typed: Option<String>,
}

impl State {
    pub fn closed(&mut self) {
        self.typed = None;
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    Part(String, Option<Glow>),
    /// How many there are in a connector.
    Size(String, u32),
    Typed(String),
    Enter,
}

fn tell(e: Event) -> Message {
    send(super::Event::Lights(e))
}

fn all_with(g: Glow) -> Message {
    Message::Save(Setting::Word("lights", g.word()))
}

pub fn parts(i: &Shell) -> &[Part] {
    match &i.lights {
        Some(Now::Here(all)) => all,
        _ => &[],
    }
}

/// Whether there is some connector whose lights have to be counted.
pub fn is_open(i: &Shell) -> bool {
    parts(i).iter().any(|p| p.zones.iter().any(|z| z.is_open()))
}

pub fn word(g: Glow) -> String {
    match g {
        Glow::Theme => t("Like the theme").to_owned(),
        Glow::Off => t("Turned off").to_owned(),
        Glow::One(c) => format!("#{}", c.hex()),
    }
}

pub fn update(i: &mut Shell, e: Event) -> Task<Message> {
    let done = match e {
        Event::Part(name, g) => prefs::set_light_part(&i.paths, &name, g),
        Event::Size(zone, n) => prefs::update(&i.paths, &["light_sizes", &zone], i64::from(n)),
        Event::Typed(text) => {
            i.set.lights.typed = Some(text.trim_start_matches('#').chars().filter(char::is_ascii_hexdigit).take(6).collect());
            return Task::none();
        }
        Event::Enter => {
            let typed = i.set.lights.typed.take();
            // Out of the field, so that the next letters go to the search.
            let out = operation::focus("nothing");
            return match typed.and_then(|t| Color::try_from(format!("#{t}")).ok()) {
                Some(c) => Task::batch([out, Task::done(all_with(Glow::One(c)))]),
                None => out,
            };
        }
    };
    match done {
        Ok(p) => {
            i.e.settings = p;
            i.tell_lights();
        }
        Err(e) => eprintln!("{e}"),
    }
    Task::none()
}

/// The ones of the theme go first.
fn swatches<'a>(i: &Shell, now: Color, pick: impl Fn(Color) -> Message) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let mut all = vec![c.accent.with_alpha(255), c.second.with_alpha(255)];
    all.extend(COLORS.map(|(r, g, b)| Color { r, g, b, a: 255 }));
    all.dedup();
    let one = |x: Color| {
        let inner = e.piece(SMALL).fill(color(x)).hover(color(x)).on_press(pick(x)).around(Space::new().width(30).height(30));
        // The chosen one has a ring.
        let ring = e.piece(SMALL).border(vec![color(if x == now { c.text } else { c.text.with_alpha(0) })], 2.0);
        ring.around(container(inner).padding(4))
    };
    row(all.into_iter().map(one)).spacing(4).wrap().into()
}

/// How it will look, more or less.
fn strip<'a>(i: &Shell) -> Piece<'a> {
    let (e, c, a) = (&i.e, &i.e.theme.colors, &i.e.settings);
    let mix = |n: u8| {
        let at = f32::from(n) / f32::from(DRAWN - 1);
        let [x, y] = [c.accent, c.second].map(|c| [c.r, c.g, c.b].map(f32::from));
        let [r, g, b] = [0, 1, 2].map(|k| (x[k] + (y[k] - x[k]) * at) as u8);
        Color { r, g, b, a: 255 }
    };
    let shine = 0.25 + 0.75 * f32::from(a.lights_brightness) / 100.0;
    let lamp = |n: u8| {
        let fill = match a.lights {
            Glow::Off => color(c.line),
            Glow::Theme => color(mix(n)).scale_alpha(shine),
            Glow::One(x) => color(x).scale_alpha(shine),
        };
        e.piece(SMALL).fill(fill).around(Space::new().width(Length::Fill).height(26))
    };
    e.piece(CONTROL).fill(color(c.raised).scale_alpha(0.4)).around(container(row((0..DRAWN).map(lamp)).spacing(6)).padding(16).width(Length::Fill))
}

fn part<'a>(i: &Shell, p: &Part) -> Piece<'a> {
    let (e, c, a) = (&i.e, &i.e.theme.colors, &i.e.settings);
    let own = a.light_parts.get(&p.name).copied();
    let set = |g: Option<Glow>| tell(Event::Part(p.name.clone(), g));
    let begin = match a.lights {
        Glow::One(x) => x,
        _ => c.accent.with_alpha(255),
    };
    let all = [
        (t("Like the rest"), own.is_none(), set(None)),
        (t("Own color"), matches!(own, Some(Glow::One(_))), set(Some(Glow::One(begin)))),
        (t("Turned off"), own == Some(Glow::Off), set(Some(Glow::Off))),
    ];
    let buttons = row(all.into_iter().map(|(name, on, m)| e.button(container(e.label(name, 16.0, if on { c.ink } else { c.text }, true)).padding([0, 15]).center_y(42), on, m))).spacing(8).wrap();
    let mut rows = vec![inset(column![e.label(p.name.clone(), 16.0, c.text, true), buttons].spacing(8))];
    if let Some(Glow::One(now)) = own {
        rows.push(inset(swatches(i, now, |x| set(Some(Glow::One(x))))));
    }
    for z in p.zones.iter().filter(|z| z.is_open()) {
        let (key, ends): (_, RangeInclusive<i64>) = (p.zone_key(z), i64::from(z.least)..=i64::from(z.most.max(z.least)));
        let now = i64::from(a.light_sizes.get(&key).copied().unwrap_or(z.count)).clamp(*ends.start(), *ends.end());
        let step = |by: i64| {
            let to = (now + by).clamp(*ends.start(), *ends.end()) as u32;
            e.button(container(e.label(format!("{by:+}"), 16.0, c.text, true)).center_x(48).center_y(42), false, tell(Event::Size(key.clone(), to)))
        };
        let [a, b, x, y] = STEPS.map(step);
        let figure = container(e.label(now.to_string(), 18.0, c.text, true)).center_x(52);
        rows.push(inset(row![container(e.label(tf("Lights in {}", &[&z.name]), 16.0, c.text, false)).width(Length::Fill).clip(true), a, b, figure, x, y].spacing(6).align_y(Center)));
    }
    card(i, rows)
}

/// For the page with all the devices, when OpenRGB is not there.
pub fn add<'a>(i: &Shell) -> Piece<'a> {
    missing(i, t("Lights of the computer (RGB)"), t("They can follow the theme. Tick OpenRGB in the list to have them here."), t("Choose"), crate::APPS)
}

pub fn view<'a>(i: &Shell) -> Piece<'a> {
    let (e, c, a) = (&i.e, &i.e.theme.colors, &i.e.settings);
    let one = match a.lights {
        Glow::One(x) => x,
        _ => c.accent.with_alpha(255),
    };
    let all = [(t("Like the theme"), a.lights == Glow::Theme, Glow::Theme), (t("One color"), matches!(a.lights, Glow::One(_)), Glow::One(one)), (t("Turned off"), a.lights == Glow::Off, Glow::Off)];
    let mut main = vec![choices(i, Opt::Lights, all.map(|(name, on, g)| (name.to_owned(), on, all_with(g))).into())];
    if let Glow::One(now) = a.lights {
        let typed = i.set.lights.typed.clone().unwrap_or_else(|| now.hex());
        let field = container(entry(i, "light", "22dcf5", &typed, false, |q| tell(Event::Typed(q)), tell(Event::Enter))).width(116);
        main.push(at(i, Opt::LightColor, column![row![e.label(Opt::LightColor.name(), 16.0, c.text, false), gap(), e.label("#", 16.0, c.muted, false), field].spacing(6).align_y(Center), swatches(i, now, |x| all_with(Glow::One(x)))].spacing(8)));
    }
    if a.lights != Glow::Off {
        let now = i64::from(a.lights_brightness);
        // In steps of five, and never so low that it looks broken.
        let to = move |v: f32| Some(((v * 20.0).round() as i64 * 5).max(5)).filter(|n| *n != now).map_or(Message::Nothing, |n| Message::Save(Setting::Number("lights_brightness", n)));
        main.push(slider(i, Opt::LightBrightness, format!("{now}%"), f32::from(a.lights_brightness) / 100.0, to));
    }
    let when = vec![told_switch(i, Opt::LightsLocked, t("They come back when you unlock it")), told_switch(i, Opt::LightsAsleep, t("Some boards keep them on with the computer off, if nobody turns them off before"))];
    let mut out = column![strip(i), card(i, main), card(i, when)].spacing(16);
    match &i.lights {
        Some(Now::Here(parts)) if !parts.is_empty() => {
            let mut all = column![container(e.label(Opt::LightParts.name(), 16.0, c.text, true)).padding([6, 10])].spacing(12);
            for p in parts {
                all = all.push(part(i, p));
            }
            if is_open(i) {
                all = all.push(container(note(i, t("A connector does not know how many lights are plugged into it. Turn the number up until the last one shines."), false)).padding([6, 10]));
            }
            out = out.push(whole(i, Opt::LightParts, all));
        }
        Some(Now::Here(_)) => out = out.push(note(i, t("OpenRGB does not know any part of this computer yet."), true)),
        _ => out = out.push(note(i, t("Looking for the lights. The first time takes some seconds."), false)),
    }
    out.push(note(i, t("The lights of the memory are left out on purpose: they share a wire with the chip that holds its speed profile (XMP), and that chip could be damaged."), false)).into()
}

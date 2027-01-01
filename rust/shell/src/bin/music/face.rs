//! What the player looks like: three pieces, one below the other, drawn from nothing but the
//! colors and the corners of the theme. Every size here is in points.

use std::time::{Duration, Instant};

use drg_core::{
    equalizer::{BANDS, Equalizer, MOST},
    i18n::{t, tf},
    theme::{Color as Ink, Corners},
};
use iced::{
    Color, Event, Font, Point, Rectangle, Renderer, Size, Theme, Vector, alignment,
    font::{Family, Weight},
    mouse,
    widget::{
        Action,
        canvas::{self, Frame, Geometry, Path, gradient::Linear},
        text,
    },
};
use shell::look::{Shape, color};

use crate::{
    App, Message, Tab,
    engine::{Entry, Kind, Order},
    spectrum::BARS,
};

pub const WIDTH: f32 = 550.0;
const MAIN: f32 = 212.0;
const EQUALIZER: f32 = 146.0;
const LIST: f32 = 342.0;
const ROW: f32 = 21.0;
const BUTTON: Shape = Shape(5.0, 5.0);
const HOLE: Shape = Shape(5.0, 4.0);
/// Two clicks closer than this are one that means it.
const DOUBLE: Duration = Duration::from_millis(400);

/// What can be clicked, dragged or turned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    /// Where the window is held from.
    Title,
    Hide,
    Close,
    /// The time: how much has gone or how much is left.
    Time,
    Seek,
    Volume,
    Equalizer,
    List,
    Previous,
    Play,
    Pause,
    Stop,
    Next,
    Find,
    Shuffle,
    Repeat,
    On,
    Preset,
    Band(usize),
    Tab(Tab),
    Row(usize),
    Scroll,
    SignIn,
    Apple,
}

const fn at(x: f32, y: f32, width: f32, height: f32) -> Rectangle {
    Rectangle { x, y, width, height }
}

const SCREEN: Rectangle = at(14.0, 34.0, 212.0, 92.0);
const TITLE: Rectangle = at(236.0, 34.0, 300.0, 30.0);
const SEEK: Rectangle = at(14.0, 134.0, 522.0, 18.0);
const VOLUME: Rectangle = at(262.0, 100.0, 158.0, 24.0);

pub fn height(app: &App) -> f32 {
    MAIN + if app.kept.equalizer { EQUALIZER } else { 0.0 } + if app.kept.list { LIST } else { 0.0 }
}

fn list_top(app: &App) -> f32 {
    MAIN + if app.kept.equalizer { EQUALIZER } else { 0.0 }
}

/// Where the words to look for are written.
pub fn field(app: &App) -> Option<Rectangle> {
    (app.kept.list && app.tab == Tab::Search && app.blocked().is_none()).then(|| at(14.0, list_top(app) + 60.0, 522.0, 30.0))
}

/// Where the rows are.
fn rows(app: &App) -> Rectangle {
    let top = list_top(app) + field(app).map_or(60.0, |f| 60.0 + f.height + 6.0);
    at(14.0, top, 522.0, list_top(app) + LIST - 42.0 - top)
}

/// How many fit whole.
pub fn fit(app: &App) -> usize {
    ((rows(app).height - 8.0) / ROW) as usize
}

fn band(top: f32, n: usize) -> Rectangle {
    at(152.0 + n as f32 * 24.2, top + 30.0, 20.0, 90.0)
}

fn zones(app: &App) -> Vec<(Rectangle, Zone)> {
    let mut all = vec![
        (at(494.0, 6.0, 19.0, 15.0), Zone::Hide),
        (at(517.0, 6.0, 19.0, 15.0), Zone::Close),
        (at(50.0, 40.0, 170.0, 42.0), Zone::Time),
        (SEEK, Zone::Seek),
        (VOLUME, Zone::Volume),
        (at(430.0, 100.0, 51.0, 24.0), Zone::Equalizer),
        (at(485.0, 100.0, 51.0, 24.0), Zone::List),
        (at(312.0, 164.0, 50.0, 34.0), Zone::Find),
        (at(370.0, 164.0, 104.0, 34.0), Zone::Shuffle),
        (at(478.0, 164.0, 58.0, 34.0), Zone::Repeat),
    ];
    for (n, z) in [Zone::Previous, Zone::Play, Zone::Pause, Zone::Stop, Zone::Next].into_iter().enumerate() {
        all.push((at(14.0 + n as f32 * 57.0, 164.0, 55.0, 34.0), z));
    }
    if app.kept.equalizer {
        all.push((at(14.0, MAIN + 30.0, 44.0, 24.0), Zone::On));
        all.push((at(62.0, MAIN + 30.0, 78.0, 24.0), Zone::Preset));
        all.extend((0..BANDS.len()).map(|n| (band(MAIN, n), Zone::Band(n))));
    }
    if app.kept.list {
        let top = list_top(app);
        for (n, tab) in Tab::ALL.into_iter().enumerate() {
            all.push((at(14.0 + n as f32 * 131.0, top + 28.0, 129.0, 26.0), Zone::Tab(tab)));
        }
        all.push((at(430.0, top + LIST - 36.0, 106.0, 24.0), Zone::Apple));
        let r = rows(app);
        if app.blocked().is_some() {
            if app.asks_to_sign_in() {
                all.push((at(r.center_x() - 90.0, r.center_y() + 14.0, 180.0, 36.0), Zone::SignIn));
            }
        } else {
            let list = app.shown();
            if list.len() > fit(app) {
                all.push((at(r.x + r.width - 16.0, r.y + 3.0, 13.0, r.height - 6.0), Zone::Scroll));
            }
            for n in 0..fit(app).min(list.len().saturating_sub(app.scroll)) {
                all.push((at(r.x + 4.0, r.y + 4.0 + n as f32 * ROW, r.width - 22.0, ROW), Zone::Row(app.scroll + n)));
            }
        }
    }
    for top in [Some(0.0), app.kept.equalizer.then_some(MAIN), app.kept.list.then(|| list_top(app))].into_iter().flatten() {
        all.push((at(0.0, top, WIDTH, 26.0), Zone::Title));
    }
    all
}

/// What the pointer is doing.
#[derive(Debug, Default)]
pub struct Hand {
    over: Option<Zone>,
    held: Option<Zone>,
    last: Option<(Zone, Instant)>,
}

/// From 0 to 1, along the zone. The bands go from bottom to top.
fn along(zone: Zone, r: Rectangle, p: Point) -> f32 {
    let knob = match zone {
        Zone::Band(_) => 12.0,
        Zone::Scroll => 30.0,
        _ => 26.0,
    };
    let (from, room) = match zone {
        Zone::Band(_) | Zone::Scroll => (p.y - r.y, r.height),
        _ => (p.x - r.x, r.width),
    };
    let f = ((from - knob / 2.0) / (room - knob)).clamp(0.0, 1.0);
    if matches!(zone, Zone::Band(_)) { 1.0 - f } else { f }
}

pub struct Face<'a>(pub &'a App);

impl canvas::Program<Message> for Face<'_> {
    type State = Hand;

    fn update(&self, hand: &mut Hand, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<Message>> {
        let Event::Mouse(event) = event else { return None };
        let app = self.0;
        let p = cursor.position().map(|p| p - Vector::new(bounds.x, bounds.y));
        let all = zones(app);
        let found = p.and_then(|p| all.iter().find(|(r, _)| r.contains(p)).copied());
        let drags = |z: Zone| matches!(z, Zone::Seek | Zone::Volume | Zone::Band(_) | Zone::Scroll);
        match event {
            mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft => {
                if let Some(z) = hand.held.filter(|z| drags(*z)) {
                    let (r, _) = all.iter().find(|(_, o)| *o == z)?;
                    return Some(Action::publish(Message::Drag(z, along(z, *r, p?))).and_capture());
                }
                let over = found.map(|(_, z)| z);
                if std::mem::replace(&mut hand.over, over) == over {
                    return None;
                }
                app.chrome.clear();
                Some(Action::request_redraw())
            }
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                let (r, z) = found?;
                // The system takes the window from here, and the button never comes back up.
                hand.held = (z != Zone::Title).then_some(z);
                app.chrome.clear();
                let twice = hand.last.replace((z, Instant::now())).is_some_and(|(o, when)| o == z && when.elapsed() < DOUBLE);
                if twice {
                    hand.last = None;
                }
                let m = match z {
                    z if drags(z) => Message::Drag(z, along(z, r, p?)),
                    Zone::Row(n) if twice => Message::Start(n),
                    Zone::Title | Zone::Row(_) => Message::Press(z),
                    // The rest act when let go, as buttons do.
                    _ => return Some(Action::request_redraw().and_capture()),
                };
                Some(Action::publish(m).and_capture())
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => {
                let z = hand.held.take()?;
                app.chrome.clear();
                let good = match z {
                    Zone::Row(_) => false,
                    z => drags(z) || found.is_some_and(|(_, o)| o == z),
                };
                Some(if good { Action::publish(if drags(z) { Message::Drop(z) } else { Message::Press(z) }) } else { Action::request_redraw() })
            }
            mouse::Event::WheelScrolled { delta } => {
                let y = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / 40.0,
                };
                // Over the list it goes through it. Anywhere else it is the volume, as always.
                let list = app.kept.list && p?.y > list_top(app);
                Some(Action::publish(if list { Message::Roll(y) } else { Message::Louder(y * 0.04) }).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, hand: &Hand, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let app = self.0;
        let still = app.chrome.draw(renderer, bounds.size(), |f| Pen::new(app, f).still(hand));
        let mut f = Frame::new(renderer, bounds.size());
        Pen::new(app, &mut f).moving(hand);
        vec![still, f.into_geometry()]
    }

    fn mouse_interaction(&self, hand: &Hand, _: Rectangle, _: mouse::Cursor) -> mouse::Interaction {
        match hand.over {
            None | Some(Zone::Title | Zone::Row(_)) => mouse::Interaction::default(),
            Some(_) => mouse::Interaction::Pointer,
        }
    }
}

fn mix(a: Color, b: Color, much: f32) -> Color {
    let m = |a: f32, b: f32| a + (b - a) * much;
    Color { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b), a: 1.0 }
}

/// The first one that can be read on `back`, or the one that reads best.
fn readable(back: Ink, all: &[Ink]) -> Color {
    let best = || all.iter().copied().max_by(|a, b| a.contrast(back).total_cmp(&b.contrast(back)));
    color(all.iter().copied().find(|c| c.contrast(back) >= 4.5).or_else(best).unwrap_or(back))
}

fn ink(c: Color) -> Ink {
    let [r, g, b, a] = c.into_rgba8();
    Ink { r, g, b, a }
}

pub fn clock(seconds: f32) -> String {
    let s = seconds as u32;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

pub fn preset(e: Equalizer) -> &'static str {
    match e {
        Equalizer::Flat => t("Flat"),
        Equalizer::Natural => t("Natural"),
        Equalizer::Bass => t("Bass"),
        Equalizer::Rock => t("Rock"),
        Equalizer::Pop => t("Pop"),
        Equalizer::Voice => t("Voice"),
        Equalizer::Custom => t("Custom"),
    }
}

/// What the field of the search is painted with: the glass, the letters and the dim ones.
pub fn field_colors(app: &App) -> [Color; 4] {
    let s = Skin::new(app);
    [s.glass, s.lit, s.dim, s.accent]
}

struct Skin {
    body: Color,
    light: Color,
    dark: Color,
    button: Color,
    /// What is written on the body and on the buttons.
    text: Color,
    faint: Color,
    on_button: Color,
    accent: Color,
    second: Color,
    alert: Color,
    /// The screens: their glass, what is lit and what is off.
    glass: Color,
    lit: Color,
    dim: Color,
}

impl Skin {
    fn new(app: &App) -> Self {
        let c = &app.look.theme.colors;
        let body = color(c.panel.with_alpha(255));
        let glass = mix(color(c.window.with_alpha(255)), Color::BLACK, 0.55);
        let button = color(c.raised.with_alpha(255));
        let lit = readable(ink(glass), &[c.accent, c.second, c.text]);
        Self {
            light: mix(button, Color::WHITE, 0.28),
            dark: mix(body, Color::BLACK, 0.6),
            text: color(c.text),
            faint: color(c.muted),
            on_button: readable(c.raised, &[c.text, c.ink]),
            accent: color(c.accent),
            second: color(c.second),
            alert: color(c.alert),
            dim: mix(glass, lit, 0.55),
            body,
            glass,
            button,
            lit,
        }
    }
}

struct Pen<'a> {
    app: &'a App,
    f: &'a mut Frame,
    s: Skin,
}

#[derive(Clone, Copy)]
enum Side {
    Left,
    Center,
    Right,
}

impl<'a> Pen<'a> {
    fn new(app: &'a App, f: &'a mut Frame) -> Self {
        Self { app, f, s: Skin::new(app) }
    }

    fn fill(&mut self, r: Rectangle, shape: Shape, with: impl Into<canvas::Fill>) {
        self.f.fill(&self.app.look.path(r, shape), with);
    }

    /// Something that sticks out, or sinks when it is pressed.
    fn relief(&mut self, r: Rectangle, shape: Shape, face: Color, sunk: bool) {
        let (top, bottom) = if sunk { (self.s.dark, self.s.light) } else { (self.s.light, self.s.dark) };
        let inner = at(r.x + 1.0, r.y + 1.0, r.width - 2.0, r.height - 2.0);
        // Light from above: the border goes from one to the other.
        self.fill(r, shape, Linear::new(r.position(), Point::new(r.x + r.height * 0.4, r.y + r.height)).add_stop(0.0, top).add_stop(0.45, top).add_stop(0.6, bottom).add_stop(1.0, bottom));
        let (a, b) = if sunk { (mix(face, Color::BLACK, 0.3), face) } else { (mix(face, Color::WHITE, 0.1), mix(face, Color::BLACK, 0.22)) };
        self.fill(inner, Shape(shape.0 - 1.0, shape.1 - 0.6), Linear::new(inner.position(), Point::new(inner.x, inner.y + inner.height)).add_stop(0.0, a).add_stop(1.0, b));
    }

    /// A hole with glass.
    fn hole(&mut self, r: Rectangle) {
        self.fill(r, HOLE, Linear::new(r.position(), Point::new(r.x, r.y + r.height)).add_stop(0.0, self.s.dark).add_stop(1.0, mix(self.s.body, self.s.light, 0.5)));
        self.fill(at(r.x + 1.5, r.y + 1.5, r.width - 3.0, r.height - 3.0), Shape(4.0, 3.2), self.s.glass);
    }

    fn mono(&self) -> Font {
        Font { family: Family::Name(self.app.mono), weight: Weight::Bold, ..Font::DEFAULT }
    }

    fn write(&mut self, what: impl Into<String>, p: Point, size: f32, c: Color, font: Font, side: Side) {
        self.f.fill_text(canvas::Text {
            content: what.into(),
            position: p,
            color: c,
            size: size.into(),
            font,
            align_x: match side {
                Side::Left => text::Alignment::Left,
                Side::Center => text::Alignment::Center,
                Side::Right => text::Alignment::Right,
            },
            align_y: alignment::Vertical::Center,
            ..canvas::Text::default()
        });
    }

    fn polygon(&mut self, dots: &[(f32, f32)], c: Color) {
        let path = Path::new(|b| {
            b.move_to(dots[0].into());
            dots[1..].iter().for_each(|d| b.line_to((*d).into()));
            b.close();
        });
        self.f.fill(&path, c);
    }

    fn block(&mut self, r: Rectangle, c: Color) {
        self.f.fill_rectangle(r.position(), r.size(), c);
    }

    /// Everything that only changes when something is touched.
    fn still(&mut self, hand: &Hand) {
        let app = self.app;
        self.module(0.0, MAIN, "DRG AMP");
        self.hole(SCREEN);
        self.hole(TITLE);
        self.album();
        self.volume(hand);
        self.hole(at(SEEK.x, SEEK.y + 4.0, SEEK.width, SEEK.height - 8.0));
        if app.kept.equalizer {
            self.module(MAIN, EQUALIZER, &t("Equalizer").to_uppercase());
            self.equalizer(hand);
        }
        if app.kept.list {
            self.module(list_top(app), LIST, &t("Apple Music list").to_uppercase());
            self.list(hand);
        }
        for (r, z) in zones(app) {
            self.button(r, z, hand);
        }
    }

    fn module(&mut self, top: f32, tall: f32, title: &str) {
        let r = at(0.0, top, WIDTH, tall);
        let shape = Shape(10.0, 10.0);
        let body = self.s.body;
        self.relief(r, shape, body, false);
        // The name between grooves, as in the players of back then.
        let font = self.app.look.font(true);
        let half = title.chars().count() as f32 * 4.6 + 14.0;
        let right = if top == 0.0 { 486.0 } else { WIDTH - 14.0 };
        for (from, to) in [(14.0, WIDTH / 2.0 - half), (WIDTH / 2.0 + half, right)] {
            for y in [9.0, 14.0] {
                let (groove, edge) = (self.s.accent, self.s.dark);
                self.block(at(from, top + y, to - from, 2.0), groove.scale_alpha(0.75));
                self.block(at(from, top + y + 2.0, to - from, 1.0), edge);
            }
        }
        let c = self.s.text;
        self.write(title, Point::new(WIDTH / 2.0, top + 13.0), 13.0, c, font, Side::Center);
    }

    fn album(&mut self) {
        let app = self.app;
        let (mono, ui) = (self.mono(), app.look.font(false));
        let (lit, faint) = (self.s.lit, self.s.faint);
        self.hole(at(236.0, 70.0, 40.0, 22.0));
        if app.bitrate > 0.0 && app.track.is_some() {
            self.write(format!("{:.0}", app.bitrate), Point::new(256.0, 81.0), 12.5, lit, mono, Side::Center);
        }
        self.write("kbps", Point::new(282.0, 81.0), 12.0, faint, ui, Side::Left);
        if let Some(track) = &app.track {
            let text = if track.preview { t("Only a preview").to_owned() } else { track.album.clone() };
            let c = if track.preview { self.s.alert } else { faint };
            self.f.with_clip(at(322.0, 70.0, 214.0, 22.0), |f| Pen::new(app, f).write(text, Point::new(322.0, 81.0), 13.0, c, ui, Side::Left));
        }
    }

    /// How far along, with what has gone lit, and its knob.
    fn slider(&mut self, r: Rectangle, f: f32, held: bool) {
        let x = r.x + f * (r.width - 26.0);
        let face = if held { self.s.accent } else { self.s.button };
        let knob = at(x, r.y, 26.0, r.height);
        self.relief(knob, BUTTON, face, false);
        let c = if held { readable(self.app.look.theme.colors.accent, &[self.app.look.theme.colors.ink, self.app.look.theme.colors.text]) } else { self.s.accent };
        self.block(at(knob.center_x() - 1.0, knob.y + 4.0, 2.0, knob.height - 8.0), c);
    }

    fn volume(&mut self, hand: &Hand) {
        let c = self.s.faint;
        // The speaker.
        self.polygon(&[(236.0, 108.5), (240.0, 108.5), (246.0, 103.0), (246.0, 121.0), (240.0, 115.5), (236.0, 115.5)], c);
        let v = self.app.kept.volume;
        let waves = if v > 0.5 { 2 } else { usize::from(v > 0.0) };
        for n in 0..waves {
            let n = n as f32;
            self.block(at(249.0 + n * 4.0, 109.0 - n * 2.5, 2.0, 6.0 + n * 5.0), c);
        }
        let track = at(VOLUME.x, VOLUME.y + 6.0, VOLUME.width, VOLUME.height - 12.0);
        self.hole(track);
        let filled = v * (track.width - 26.0) + 13.0;
        // Louder, warmer.
        let warm = mix(self.s.second, self.s.accent, v);
        self.fill(at(track.x + 3.0, track.y + 3.0, filled - 3.0, track.height - 6.0), Shape(3.0, 2.0), Linear::new(track.position(), Point::new(track.x + filled, track.y)).add_stop(0.0, self.s.second).add_stop(1.0, warm));
        self.slider(VOLUME, v, hand.held == Some(Zone::Volume));
    }

    fn equalizer(&mut self, hand: &Hand) {
        let prefs = &self.app.look.settings;
        let (now, gains) = (prefs.equalizer, prefs.equalizer.gains(&prefs.equalizer_bands));
        let graph = at(14.0, MAIN + 62.0, 126.0, 70.0);
        self.hole(graph);
        let dim = self.s.dim;
        self.block(at(graph.x + 3.0, graph.center_y() - 0.5, graph.width - 6.0, 1.0), dim.scale_alpha(0.5));
        let y = |gain: f64| graph.center_y() - (gain / MOST) as f32 * (graph.height / 2.0 - 7.0);
        let x = |n: usize| graph.x + 8.0 + n as f32 * (graph.width - 16.0) / (BANDS.len() - 1) as f32;
        let curve = Path::new(|b| {
            b.move_to(Point::new(x(0), y(gains[0])));
            for n in 1..gains.len() {
                let middle = f32::midpoint(x(n - 1), x(n));
                b.bezier_curve_to(Point::new(middle, y(gains[n - 1])), Point::new(middle, y(gains[n])), Point::new(x(n), y(gains[n])));
            }
        });
        let c = if now == Equalizer::Flat { dim } else { self.s.lit };
        self.f.stroke(&curve, canvas::Stroke::default().with_color(c).with_width(2.0));
        let font = self.app.look.font(false);
        for (n, gain) in gains.iter().enumerate() {
            let r = band(MAIN, n);
            let track = at(r.center_x() - 4.0, r.y, 8.0, r.height);
            self.hole(track);
            let f = (gain / MOST) as f32;
            let y = r.center_y() - f * (r.height - 12.0) / 2.0;
            let c = mix(self.s.second, if f > 0.0 { self.s.accent } else { self.s.dim }, f.abs());
            self.block(at(track.x + 2.5, y.min(r.center_y()), 3.0, (y - r.center_y()).abs().max(1.0)), c);
            let held = hand.held == Some(Zone::Band(n));
            let face = if held { self.s.accent } else { self.s.button };
            self.relief(at(r.x, y - 6.0, r.width, 12.0), Shape(3.0, 3.0), face, false);
            let mark = if held { self.s.dark } else { self.s.accent };
            self.block(at(r.x + 4.0, y - 1.0, r.width - 8.0, 2.0), mark);
            let hertz = BANDS[n];
            let name = if hertz >= 1000 { format!("{}k", f32::from(hertz) / 1000.0) } else { hertz.to_string() };
            let c = self.s.faint;
            self.write(name, Point::new(r.center_x(), MAIN + 130.0), 9.5, c, font, Side::Center);
        }
    }

    fn list(&mut self, hand: &Hand) {
        let app = self.app;
        let (r, ui, mono) = (rows(app), app.look.font(false), self.mono());
        let (lit, dim, faint) = (self.s.lit, self.s.dim, self.s.faint);
        if let Some(f) = field(app) {
            self.hole(f);
        }
        self.hole(r);
        let foot = list_top(app) + LIST - 24.0;
        let all = app.shown();
        if let Some(why) = app.blocked() {
            let up = if app.asks_to_sign_in() { 24.0 } else { 0.0 };
            for (n, line) in why.into_iter().enumerate() {
                self.write(line, Point::new(r.center_x(), r.center_y() - up + (n as f32 - 0.5) * 21.0), 14.5, lit, ui, Side::Center);
            }
            return;
        }
        if all.is_empty() {
            self.write(app.empty(), r.center(), 14.5, dim, ui, Side::Center);
        }
        let digits = all.len().to_string().len().max(2);
        for (n, e) in all.iter().enumerate().skip(app.scroll).take(fit(app)) {
            let line = at(r.x + 4.0, r.y + 4.0 + (n - app.scroll) as f32 * ROW, r.width - if all.len() > fit(app) { 22.0 } else { 8.0 }, ROW);
            let playing = app.is_current(n, e);
            if app.chosen == Some(n) {
                let c = self.s.accent.scale_alpha(0.32);
                self.fill(line, Shape(3.0, 3.0), c);
            } else if hand.over == Some(Zone::Row(n)) {
                self.fill(line, Shape(3.0, 3.0), lit.scale_alpha(0.1));
            }
            let c = if playing { self.s.text } else { lit };
            let y = line.center_y();
            let wide = digits as f32 * 8.0 + 8.0;
            let mark = match e.kind {
                Kind::Album => "LP".to_owned(),
                Kind::Playlist => "PL".to_owned(),
                Kind::Queue | Kind::Song => (n + 1).to_string(),
            };
            if playing {
                let x = line.x + wide - 10.0;
                self.polygon(&[(x - 8.0, y - 5.0), (x, y), (x - 8.0, y + 5.0)], c);
            } else {
                self.write(mark, Point::new(line.x + wide - 2.0, y), 12.5, dim, mono, Side::Right);
            }
            let time = if e.length > 0.0 { clock(e.length) } else { String::new() };
            let end = time.len() as f32 * 7.7 + 8.0;
            let name = if e.artist.is_empty() { e.title.clone() } else { format!("{} - {}", e.artist, e.title) };
            let text = at(line.x + wide + 6.0, line.y, line.width - wide - 6.0 - end, ROW);
            self.f.with_clip(text, |f| Pen::new(app, f).write(name, Point::new(text.x, y), 13.0, c, mono, Side::Left));
            self.write(time, Point::new(line.x + line.width - 4.0, y), 12.5, if playing { c } else { dim }, mono, Side::Right);
        }
        let sum: f32 = all.iter().map(|e| e.length).sum();
        let text = match (&app.notice, sum > 0.0) {
            (Some((n, _)), _) => n.clone(),
            (None, true) => tf("{} songs, {}", &[&all.iter().filter(|e| e.length > 0.0).count(), &clock(sum)]),
            (None, false) if all.is_empty() => String::new(),
            (None, false) => tf("{} in all", &[&all.len()]),
        };
        let c = if app.notice.is_some() { self.s.alert } else { faint };
        self.f.with_clip(at(18.0, foot - 11.0, 400.0, 22.0), |f| Pen::new(app, f).write(text, Point::new(18.0, foot), 13.0, c, ui, Side::Left));
    }

    fn button(&mut self, r: Rectangle, z: Zone, hand: &Hand) {
        let app = self.app;
        let on = match z {
            Zone::Equalizer => app.kept.equalizer,
            Zone::List => app.kept.list,
            Zone::Shuffle => app.shuffle,
            Zone::Repeat => app.repeat > 0,
            Zone::On => app.look.settings.equalizer != Equalizer::Flat,
            Zone::Tab(tab) => app.tab == tab,
            _ => false,
        };
        match z {
            Zone::Title | Zone::Time | Zone::Seek | Zone::Volume | Zone::Band(_) | Zone::Row(_) => return,
            Zone::Scroll => {
                let most = app.shown().len() - fit(app);
                let y = r.y + app.scroll as f32 / most as f32 * (r.height - 30.0);
                let face = if hand.held == Some(z) { self.s.accent } else { self.s.button };
                self.relief(at(r.x, y, r.width, 30.0), Shape(4.0, 3.0), face, false);
                return;
            }
            _ => {}
        }
        let (held, over) = (hand.held == Some(z) && hand.over == Some(z), hand.over == Some(z));
        let sunk = held || matches!(z, Zone::Tab(_)) && on;
        let face = if over && !sunk { mix(self.s.button, self.s.accent, 0.25) } else { self.s.button };
        self.relief(r, if r.height < 20.0 { Shape(3.0, 3.0) } else { BUTTON }, face, sunk);
        let push = if held { 1.0 } else { 0.0 };
        let (x, y) = (r.center_x() + push, r.center_y() + push);
        let c = if z == Zone::Play && app.playing || matches!(z, Zone::Tab(_)) && on { readable(ink(face), &[app.look.theme.colors.accent, app.look.theme.colors.second, app.look.theme.colors.text]) } else { self.s.on_button };
        let bar = |x: f32, w: f32| at(x, y - 7.0, w, 14.0);
        let strong = app.look.font(true);
        match z {
            Zone::Hide => self.block(at(x - 4.5, y + 2.0, 9.0, 2.0), c),
            Zone::Close => {
                for (a, b) in [(-4.0, 4.0), (4.0, -4.0)] {
                    let line = Path::line(Point::new(x - 4.0, y + a), Point::new(x + 4.0, y + b));
                    self.f.stroke(&line, canvas::Stroke::default().with_color(c).with_width(2.0));
                }
            }
            Zone::Previous => {
                self.block(bar(x - 9.0, 3.0), c);
                self.polygon(&[(x + 1.0, y - 7.0), (x + 1.0, y + 7.0), (x - 6.0, y)], c);
                self.polygon(&[(x + 9.0, y - 7.0), (x + 9.0, y + 7.0), (x + 2.0, y)], c);
            }
            Zone::Play => self.polygon(&[(x - 5.0, y - 8.0), (x - 5.0, y + 8.0), (x + 8.0, y)], c),
            Zone::Pause => {
                self.block(bar(x - 6.0, 4.0), c);
                self.block(bar(x + 2.0, 4.0), c);
            }
            Zone::Stop => self.block(at(x - 6.0, y - 6.0, 12.0, 12.0), c),
            Zone::Next => {
                self.polygon(&[(x - 9.0, y - 7.0), (x - 9.0, y + 7.0), (x - 2.0, y)], c);
                self.polygon(&[(x - 1.0, y - 7.0), (x - 1.0, y + 7.0), (x + 6.0, y)], c);
                self.block(bar(x + 6.0, 3.0), c);
            }
            Zone::Find => {
                // The button that took the record out now looks for one.
                let circle = Path::circle(Point::new(x - 2.0, y - 2.0), 6.0);
                let stroke = || canvas::Stroke::default().with_color(c).with_width(2.5);
                self.f.stroke(&circle, stroke());
                self.f.stroke(&Path::line(Point::new(x + 2.5, y + 2.5), Point::new(x + 8.0, y + 8.0)), stroke());
            }
            Zone::Equalizer | Zone::List | Zone::On | Zone::Shuffle | Zone::Repeat => {
                let light = at(r.x + 7.0 + push, y - 4.0, 5.0, 8.0);
                let lamp = if on { self.s.accent } else { mix(self.s.button, Color::BLACK, 0.5) };
                if on {
                    self.fill(at(light.x - 2.0, light.y - 2.0, 9.0, 12.0), Shape(4.0, 2.0), lamp.scale_alpha(0.3));
                }
                self.fill(light, Shape(2.0, 1.0), lamp);
                let middle = f32::midpoint(r.x + 14.0, r.x + r.width) + push;
                match z {
                    Zone::Repeat => self.repeat(middle, y, c),
                    _ => {
                        let text = match z {
                            Zone::Equalizer => "EQ",
                            Zone::List => "PL",
                            Zone::On => "ON",
                            _ => t("Shuffle"),
                        };
                        self.write(text, Point::new(middle, y), 13.0, c, strong, Side::Center);
                    }
                }
            }
            Zone::Preset => self.write(preset(app.look.settings.equalizer), Point::new(x, y), 12.5, c, strong, Side::Center),
            Zone::Tab(tab) => self.write(tab.name(), Point::new(x, y), 13.0, c, strong, Side::Center),
            Zone::SignIn => self.write(t("Sign in"), Point::new(x, y), 15.0, c, strong, Side::Center),
            Zone::Apple => self.write(t("Apple's page"), Point::new(x, y), 12.5, c, strong, Side::Center),
            _ => {}
        }
    }

    /// An arrow that comes back, with a 1 when it is always the same song.
    fn repeat(&mut self, x: f32, y: f32, c: Color) {
        let line = Path::new(|b| {
            b.move_to(Point::new(x + 6.0, y - 5.0));
            b.line_to(Point::new(x - 9.0, y - 5.0));
            b.line_to(Point::new(x - 9.0, y + 5.0));
            b.line_to(Point::new(x + 9.0, y + 5.0));
            b.line_to(Point::new(x + 9.0, y - 1.0));
        });
        self.f.stroke(&line, canvas::Stroke::default().with_color(c).with_width(2.0));
        self.polygon(&[(x + 4.0, y - 9.0), (x + 4.0, y - 1.0), (x + 10.0, y - 5.0)], c);
        if self.app.repeat == 1 {
            let font = self.app.look.font(true);
            self.write("1", Point::new(x, y + 0.5), 9.0, c, font, Side::Center);
        }
    }

    /// What moves while it plays.
    fn moving(&mut self, hand: &Hand) {
        let app = self.app;
        let lit = self.s.lit;
        // Playing, paused or stopped.
        let (x, y) = (26.0, 50.0);
        if app.playing {
            self.polygon(&[(x, y), (x, y + 14.0), (x + 11.0, y + 7.0)], lit);
        } else if app.paused && app.at > 0 {
            self.block(at(x, y, 4.0, 14.0), lit);
            self.block(at(x + 7.0, y, 4.0, 14.0), lit);
        } else {
            self.block(at(x, y + 1.0, 12.0, 12.0), lit);
        }
        self.time();
        self.spectrum();
        let length = app.length();
        let f = app.seeking.unwrap_or(if length > 0.0 { (app.at as f32 / length).min(1.0) } else { 0.0 });
        if length > 0.0 {
            let filled = at(SEEK.x + 3.0, SEEK.y + 7.0, f * (SEEK.width - 26.0) + 8.0, SEEK.height - 14.0);
            self.fill(filled, Shape(2.0, 1.0), Linear::new(filled.position(), Point::new(filled.x + filled.width, filled.y)).add_stop(0.0, self.s.second).add_stop(1.0, self.s.accent));
            self.slider(SEEK, f, hand.held == Some(Zone::Seek));
        }
        let (text, mono) = (app.sign(), self.mono());
        let inside = at(TITLE.x + 7.0, TITLE.y, TITLE.width - 14.0, TITLE.height);
        self.f.with_clip(inside, |f| Pen::new(app, f).write(text, Point::new(inside.x, inside.center_y()), SIGN, lit, mono, Side::Left));
    }

    fn time(&mut self) {
        let app = self.app;
        let length = app.length();
        let gone = app.seeking.map_or(app.at as f32, |f| f * length);
        let left = app.kept.left && length > 0.0;
        let seconds = if left { (length - gone).max(0.0) } else { gone } as u32;
        let (lit, off) = (self.s.lit, self.s.lit.scale_alpha(0.07));
        // Without anything to play there is no time.
        let there = app.track.is_some();
        // Hours do not fit, and there are no songs that long: a radio show counts minutes.
        let minutes = (seconds / 60).min(999);
        let digits = [minutes / 100, minutes / 10 % 10, minutes % 10, seconds % 60 / 10, seconds % 10];
        for (n, (d, x)) in digits.into_iter().zip([66.0, 94.0, 122.0, 162.0, 190.0]).enumerate() {
            if n == 0 && minutes < 100 {
                continue;
            }
            self.digit(Point::new(x, 42.0), there.then_some(d), lit, off);
        }
        if left && minutes < 100 {
            self.block(at(74.0, 57.0, 11.0, 3.5), lit);
        }
        for y in [51.0, 63.0] {
            self.block(at(151.0, y, 4.0, 4.0), if there { lit } else { off });
        }
    }

    /// Seven strips, some on and some off.
    fn digit(&mut self, p: Point, d: Option<u32>, lit: Color, off: Color) {
        const ON: [u8; 10] = [0b111_0111, 0b010_0100, 0b101_1101, 0b110_1101, 0b010_1110, 0b110_1011, 0b111_1011, 0b010_0101, 0b111_1111, 0b110_1111];
        let (w, h, k) = (22.0, 36.0, 4.0);
        let on = d.map_or(0, |d| ON[d as usize % 10]);
        let (left, right, top, middle, bottom) = (p.x + k / 2.0, p.x + w - k / 2.0, p.y + k / 2.0, p.y + h / 2.0, p.y + h - k / 2.0);
        // Top, top left, top right, middle, bottom left, bottom right, bottom.
        let strips = [(left, top, right, top), (left, top, left, middle), (right, top, right, middle), (left, middle, right, middle), (left, middle, left, bottom), (right, middle, right, bottom), (left, bottom, right, bottom)];
        for (n, (x0, y0, x1, y1)) in strips.into_iter().enumerate() {
            let c = if on >> n & 1 == 1 { lit } else { off };
            let e = k / 2.0;
            if y0 == y1 {
                let (x0, x1) = (x0 + 0.7, x1 - 0.7);
                self.polygon(&[(x0, y0), (x0 + e, y0 - e), (x1 - e, y0 - e), (x1, y0), (x1 - e, y0 + e), (x0 + e, y0 + e)], c);
            } else {
                let (y0, y1) = (y0 + 0.7, y1 - 0.7);
                self.polygon(&[(x0, y0), (x0 + e, y0 + e), (x0 + e, y1 - e), (x0, y1), (x0 - e, y1 - e), (x0 - e, y0 + e)], c);
            }
        }
    }

    fn spectrum(&mut self) {
        let (left, bottom, wide, tall) = (SCREEN.x + 11.0, SCREEN.y + SCREEN.height - 6.0, 10.0, 34.0);
        // In steps, like the lights of an amplifier.
        let steps = 11u8;
        let step = tall / f32::from(steps);
        for n in 0..BARS {
            let x = left + n as f32 * wide;
            let on = (self.app.bars[n] * f32::from(steps)).round() as u8;
            for s in 0..steps {
                let f = f32::from(s) / f32::from(steps - 1);
                let c = if f < 0.6 { mix(self.s.second, self.s.accent, f / 0.6) } else { mix(self.s.accent, self.s.alert, (f - 0.6) / 0.4) };
                let y = bottom - f32::from(s + 1) * step;
                if s < on {
                    self.block(at(x, y, wide - 2.0, step - 1.0), c);
                } else if s == 0 {
                    self.block(at(x, y, wide - 2.0, step - 1.0), c.scale_alpha(0.25));
                }
            }
            let peak = self.app.peaks[n];
            if peak > 0.06 {
                let c = self.s.text;
                self.block(at(x, bottom - peak * tall - 1.5, wide - 2.0, 1.5), c);
            }
        }
    }
}

/// The size of the letters of the name of the song, and how many fit.
const SIGN: f32 = 15.0;
pub const SIGN_ROOM: usize = ((TITLE.width - 14.0) / (SIGN * 0.6)) as usize;

/// What each button asks for, when it is only that.
pub fn order(z: Zone) -> Option<Order> {
    Some(match z {
        Zone::Previous => Order::Previous,
        Zone::Play => Order::Play,
        Zone::Pause => Order::Pause,
        Zone::Stop => Order::Stop,
        Zone::Next => Order::Next,
        Zone::SignIn => Order::SignIn,
        Zone::Apple => Order::Show,
        _ => return None,
    })
}

/// What starts when a row is opened.
pub fn open(all: &[Entry], n: usize) -> Option<Order> {
    let e = all.get(n)?;
    Some(match e.kind {
        Kind::Queue => Order::Jump { to: n },
        Kind::Album | Kind::Playlist => Order::Open { kind: e.kind, id: e.id.clone() },
        Kind::Song => {
            let songs = || all.iter().enumerate().filter(|(_, e)| e.kind == Kind::Song);
            Order::Songs { ids: songs().map(|(_, e)| e.id.clone()).collect(), at: songs().position(|(i, _)| i == n)? }
        }
    })
}

pub fn size(app: &App) -> Size {
    Size::new(WIDTH, height(app))
}

pub fn corner(app: &App) -> f32 {
    if app.look.theme.windows.corners == Corners::Round { 5.0 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::{Entry, Kind, Order, clock, open};

    #[test]
    fn what_a_row_starts() {
        let e = |kind, id: &str| Entry { kind, id: id.into(), title: String::new(), artist: String::new(), length: 0.0 };
        let all = [e(Kind::Album, "a"), e(Kind::Song, "b"), e(Kind::Song, "c")];
        assert_eq!(open(&all, 0), Some(Order::Open { kind: Kind::Album, id: "a".into() }));
        // The place is among the songs, not in the list.
        assert_eq!(open(&all, 2), Some(Order::Songs { ids: vec!["b".into(), "c".into()], at: 1 }));
        assert_eq!(open(&all, 3), None);
    }

    #[test]
    fn times() {
        assert_eq!([clock(0.0), clock(61.9), clock(3723.0)], ["0:00", "1:01", "1:02:03"]);
    }
}

//! What makes each theme look different: colors, font and, above all, the shape
//! of things. The same piece comes out round, cut or square.

use std::{
    borrow::Cow,
    sync::Mutex,
    time::{Duration, Instant},
};

use iced::{
    Color, Element, Event, Font, Length, Point, Rectangle, Renderer, Size, Theme as IcedTheme,
    font::{Family, Weight},
    mouse, window,
    widget::{
        Action, Canvas, Stack, Text,
        canvas::{self, Frame, Geometry, Path, Stroke, Style, gradient::Linear},
        container,
        text,
    },
};
use drg_core::{
    settings::Prefs,
    theme::{self, Corners, Meters, Theme},
};

#[derive(Debug, Clone)]
pub struct Look {
    pub theme: Theme,
    pub settings: Prefs,
    ui: &'static str,
    display: Option<&'static str>,
}

/// Corner size when it is round and when it is cut.
#[derive(Debug, Clone, Copy)]
pub struct Shape(pub f32, pub f32);

pub const CARD: Shape = Shape(26.0, 20.0);
pub const CONTROL: Shape = Shape(15.0, 10.0);
pub const SMALL: Shape = Shape(7.0, 5.0);

pub fn color(c: theme::Color) -> Color {
    Color::from_rgba8(c.r, c.g, c.b, f32::from(c.a) / 255.0)
}

/// iced wants font names that live forever. Each one is kept once.
fn intern(name: &str) -> &'static str {
    static SEEN: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(n) = seen.iter().find(|n| **n == name) {
        return n;
    }
    let n: &'static str = Box::leak(name.to_owned().into_boxed_str());
    seen.push(n);
    n
}

macro_rules! fonts {
    ($($f:literal),* $(,)?) => { [$(($f, include_bytes!(concat!("../../../fonts/", $f)).as_slice())),*] };
}

/// The ones the themes ask for. Each `display` is here too, in weight 400: with another, a different font is drawn.
static FONTS: [(&str, &[u8]); 16] = fonts!(
    "Nunito-600.ttf",
    "Nunito-700.ttf",
    "ChakraPetch-SemiBold.ttf",
    "ChakraPetch-Bold.ttf",
    "JetBrainsMono-500.ttf",
    "JetBrainsMono-700.ttf",
    "Bangers-Regular.ttf",
    "BlackOpsOne-Regular.ttf",
    "Comfortaa-Regular.ttf",
    "NewRocker-Regular.ttf",
    "Oxanium-SemiBold.ttf",
    "RacingSansOne-Regular.ttf",
    "Righteous-Regular.ttf",
    "TiltNeon-Regular.ttf",
    "VT323-Regular.ttf",
    "ZenDots-Regular.ttf",
);

pub fn fonts() -> Vec<Cow<'static, [u8]>> {
    FONTS.iter().map(|(_, bytes)| Cow::Borrowed(*bytes)).collect()
}

impl Look {
    pub fn new(theme: Theme, settings: Prefs) -> Self {
        let ui = intern(&theme.fonts.ui);
        let display = theme.fonts.display.as_ref().map(|f| intern(&f.name));
        Self { theme, settings, ui, display }
    }

    /// A panel color with the chosen transparency.
    pub fn translucent(&self, c: theme::Color) -> Color {
        color(c).scale_alpha(1.0 - f32::from(self.settings.transparency) / 100.0)
    }

    pub fn font(&self, strong: bool) -> Font {
        let mono = self.ui == "JetBrains Mono";
        let weight = match (strong, mono) {
            (true, _) => Weight::Bold,
            (false, true) => Weight::Medium,
            (false, false) => Weight::Semibold,
        };
        Font { family: Family::Name(self.ui), weight, ..Font::DEFAULT }
    }

    /// `size` is meant for 16; the font of each theme may be a little different.
    pub fn label<'a>(&self, t: impl text::IntoFragment<'a>, size: f32, c: theme::Color, strong: bool) -> Text<'a> {
        let size = size * f32::from(self.theme.fonts.size) / 16.0;
        Text::new(t).size(size).font(self.font(strong)).color(color(c)).wrapping(text::Wrapping::None)
    }

    /// What goes in the bar, the titles and the clock of the lock screen, in the font the theme has for them, if it has one.
    pub fn sign<'a>(&self, t: impl text::IntoFragment<'a>, size: f32, c: theme::Color, strong: bool) -> Text<'a> {
        let (Some(name), Some(f)) = (self.display, &self.theme.fonts.display) else { return self.label(t, size, c, strong) };
        // These come in one weight.
        let font = Font { family: Family::Name(name), ..Font::DEFAULT };
        // These two have a narrow space: with one, the words look joined.
        let t = if matches!(name, "Bangers" | "Racing Sans One") { t.into_fragment().replace(' ', "  ").into() } else { t.into_fragment() };
        Text::new(t).size(size * f32::from(f.size) / 16.0).font(font).color(color(c)).wrapping(text::Wrapping::None)
    }

    pub(crate) fn path(&self, r: Rectangle, f: Shape) -> Path {
        path(self.theme.windows.corners, r, f)
    }

    pub fn piece<M>(&self, shape: Shape) -> Piece<M> {
        Piece { corners: self.theme.windows.corners, shape, background: Color::TRANSPARENT, hover: None, border: None, timer: None, on_press: None, other: None, opaque: false }
    }

    /// The panel everything else sits on.
    pub fn card<'a, M: Clone + 'a>(&self, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
        let mut p = self.piece(CARD).fill(self.translucent(self.theme.colors.panel)).border(vec![color(self.theme.colors.edge)], 1.0);
        p.opaque = true;
        p.around(content)
    }

    /// A button. When active it takes the color of the theme.
    pub fn button<'a, M: Clone + 'a>(&self, content: impl Into<Element<'a, M>>, active: bool, m: M) -> Element<'a, M> {
        let c = &self.theme.colors;
        let (background, hover) = if active { (c.accent, c.accent) } else { (c.raised, c.line) };
        self.piece(CONTROL).fill(color(background)).hover(color(hover)).on_press(m).around(content)
    }

    /// How many things are waiting, over what they wait in.
    pub fn badge<'a, M: Clone + 'a>(&self, n: usize) -> Element<'a, M> {
        let c = &self.theme.colors;
        let text = if n > 99 { "99+".to_owned() } else { n.to_string() };
        let number = self.label(text, 11.0, c.ink, true).line_height(1.0);
        self.piece(Shape(8.0, 4.0)).fill(color(c.accent)).around(container(number).padding([2, 5]))
    }

    /// A mark with slanted sides, for the workspaces of the Tokyo theme.
    pub fn slanted<'a, M: 'a>(&self, background: Color, width: f32, height: f32) -> Element<'a, M> {
        Canvas::new(Slanted(background)).width(width).height(height).into()
    }

    pub fn meter<'a, M: Clone + 'a>(&self, fraction: f32, second: bool, height: f32) -> Element<'a, M> {
        Canvas::new(Meter { look: self.clone(), fraction: fraction.clamp(0.0, 1.0), second, on_move: None::<fn(f32) -> M> }).width(Length::Fill).height(height).into()
    }

    pub fn slider<'a, M: Clone + 'a>(&self, fraction: f32, on_move: impl Fn(f32) -> M + 'a) -> Element<'a, M> {
        Canvas::new(Meter { look: self.clone(), fraction: fraction.clamp(0.0, 1.0), second: false, on_move: Some(on_move) }).width(Length::Fill).height(30).into()
    }

    /// An upright slider with the zero in the middle, up to `most` either way in steps of a half.
    pub fn fader<'a, M: 'a>(&self, value: f32, most: f32, on_move: impl Fn(f32) -> M + 'a) -> Element<'a, M> {
        Canvas::new(Fader { look: self.clone(), value, most, on_move }).width(Length::Fill).height(140).into()
    }

    /// How something went over time. Its room is that of `slots` figures, so a graph
    /// that has just started grows from the right. Without `max` it fits the highest.
    pub fn graph<'a, M: 'a>(&self, lines: Vec<Line>, max: Option<f32>, slots: usize, name: fn(f32) -> String, height: f32) -> Element<'a, M> {
        Canvas::new(Graph { look: self.clone(), lines, max, slots, name }).width(Length::Fill).height(height).into()
    }
}

/// One of the lines of a graph, oldest first.
pub struct Line {
    pub values: Vec<f32>,
    pub color: theme::Color,
}

struct Graph {
    look: Look,
    lines: Vec<Line>,
    max: Option<f32>,
    slots: usize,
    /// How a figure is written.
    name: fn(f32) -> String,
}

impl<M> canvas::Program<M> for Graph {
    type State = bool;

    fn update(&self, inner: &mut bool, event: &Event, r: Rectangle, cursor: mouse::Cursor) -> Option<Action<M>> {
        let Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) = event else { return None };
        let before = std::mem::replace(inner, cursor.is_over(r));
        (before || *inner).then(Action::request_redraw)
    }

    fn draw(&self, _: &bool, renderer: &Renderer, _: &IcedTheme, r: Rectangle, cursor: mouse::Cursor) -> Vec<Geometry> {
        let c = &self.look.theme.colors;
        let mut f = Frame::new(renderer, r.size());
        let highest = self.lines.iter().flat_map(|l| &l.values).copied().fold(0.0, f32::max);
        // A little air above, so the highest point does not touch the edge.
        let max = self.max.unwrap_or(highest * 1.15).max(f32::MIN_POSITIVE);
        let step = r.width / (self.slots.max(2) - 1) as f32;
        let y = |v: f32| (r.height - 1.0) * (1.0 - (v / max).clamp(0.0, 1.0));
        for part in 0..=4 {
            let at = (r.height - 1.0) * part as f32 / 4.0;
            f.fill_rectangle(Point::new(0.0, at), Size::new(r.width, 1.0), color(c.line).scale_alpha(if part == 4 { 1.0 } else { 0.45 }));
        }
        for line in &self.lines {
            let values = &line.values[line.values.len().saturating_sub(self.slots)..];
            let x = |i: usize| r.width - (values.len() - 1 - i) as f32 * step;
            if self.look.theme.bar.meters == Meters::Blocks && self.lines.len() == 1 {
                for (i, v) in values.iter().enumerate() {
                    f.fill_rectangle(Point::new(x(i) - step, y(*v)), Size::new((step - 1.0).max(1.0), r.height - y(*v)), color(line.color).scale_alpha(0.85));
                }
                continue;
            }
            if values.len() < 2 {
                continue;
            }
            let dots: Vec<(f32, f32)> = values.iter().enumerate().map(|(i, v)| (x(i), y(*v))).collect();
            if self.lines.len() == 1 {
                let mut area = dots.clone();
                area.extend([(r.width, r.height), (dots[0].0, r.height)]);
                f.fill(&polygon(&area), color(line.color).scale_alpha(0.16));
            }
            let stroke = Path::new(|b| {
                b.move_to(dots[0].into());
                dots[1..].iter().for_each(|d| b.line_to((*d).into()));
            });
            f.stroke(&stroke, Stroke { style: Style::Solid(color(line.color)), width: 2.0, line_join: canvas::LineJoin::Round, ..Stroke::default() });
        }
        if let Some(p) = cursor.position_in(r) {
            let back = ((r.width - p.x) / step).round() as usize;
            let found: Vec<String> = self.lines.iter().filter_map(|l| Some((self.name)(*l.values.get(l.values.len().checked_sub(back + 1)?)?))).collect();
            if !found.is_empty() {
                let x = (r.width - back as f32 * step).clamp(0.0, r.width - 1.0);
                f.fill_rectangle(Point::new(x, 0.0), Size::new(1.0, r.height), color(c.text).scale_alpha(0.6));
                let left = x > r.width / 2.0;
                f.fill_text(canvas::Text {
                    content: found.join("   "),
                    position: Point::new(if left { x - 8.0 } else { x + 8.0 }, 4.0),
                    color: color(c.text),
                    size: 14.0.into(),
                    font: self.look.font(true),
                    align_x: if left { text::Alignment::Right } else { text::Alignment::Left },
                    ..canvas::Text::default()
                });
            }
        }
        vec![f.into_geometry()]
    }
}

fn path(corners: Corners, r: Rectangle, f: Shape) -> Path {
    let cap = r.width.min(r.height) / 2.0;
    match corners {
        Corners::Square => Path::rectangle(r.position(), r.size()),
        Corners::Round => Path::rounded_rectangle(r.position(), r.size(), f.0.min(cap).into()),
        Corners::Cut => {
            let k = f.1.min(cap);
            let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.width, r.y + r.height);
            polygon(&[(x0 + k, y0), (x1 - k, y0), (x1, y0 + k), (x1, y1 - k), (x1 - k, y1), (x0 + k, y1), (x0, y1 - k), (x0, y0 + k)])
        }
    }
}

fn polygon(dots: &[(f32, f32)]) -> Path {
    Path::new(|b| {
        for (i, (x, y)) in dots.iter().enumerate() {
            let p = Point::new(*x, *y);
            if i == 0 { b.move_to(p) } else { b.line_to(p) }
        }
        b.close();
    })
}

/// The bottom edge runs out as the time does.
#[derive(Debug, Clone, Copy)]
struct Timer {
    end: Instant,
    lasts: Duration,
    color: Color,
    corners: Corners,
    shape: Shape,
}

impl Timer {
    /// From 1 to 0.
    fn left(self, now: Instant) -> f32 {
        (self.end.saturating_duration_since(now).as_secs_f32() / self.lasts.as_secs_f32().max(0.001)).min(1.0)
    }
}

impl<M> canvas::Program<M> for Timer {
    type State = ();

    fn update(&self, (): &mut (), event: &Event, _: Rectangle, _: mouse::Cursor) -> Option<Action<M>> {
        let Event::Window(window::Event::RedrawRequested(now)) = event else { return None };
        // Only this window is drawn again, and only until it ends.
        (self.end > *now).then(|| Action::request_redraw_at(*now + TIMER_STEP))
    }

    fn draw(&self, (): &(), renderer: &Renderer, _: &IcedTheme, r: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, r.size());
        let m = TIMER_WIDTH / 2.0;
        // The whole outline, of which only the bottom shows, so that it follows the corners.
        let line = path(self.corners, Rectangle { x: m, y: m, width: r.width - TIMER_WIDTH, height: r.height - TIMER_WIDTH }, self.shape);
        let tall = match self.corners {
            Corners::Round => self.shape.0 * 0.6,
            Corners::Cut => self.shape.1,
            Corners::Square => TIMER_WIDTH,
        };
        for (width, strength) in [(r.width, 0.22), (r.width * self.left(Instant::now()), 1.0)] {
            if width >= 1.0 {
                let bottom = Rectangle { x: 0.0, y: r.height - tall, width, height: tall };
                f.with_clip(bottom, |f| f.stroke(&line, Stroke { style: Style::Solid(self.color.scale_alpha(strength)), width: TIMER_WIDTH, ..Stroke::default() }));
            }
        }
        vec![f.into_geometry()]
    }
}

/// How often it moves: smooth enough for a line this short.
const TIMER_STEP: Duration = Duration::from_millis(33);
const TIMER_WIDTH: f32 = 3.0;

/// A background with the shape of the theme. If it has a message, it can be clicked.
pub struct Piece<M> {
    corners: Corners,
    shape: Shape,
    background: Color,
    hover: Option<Color>,
    border: Option<(Vec<Color>, f32)>,
    timer: Option<Timer>,
    on_press: Option<M>,
    /// With the right button.
    other: Option<M>,
    /// Keeps the clicks even if it does nothing, so they do not reach what is below.
    opaque: bool,
}

impl<M: Clone> Piece<M> {
    pub fn fill(self, background: Color) -> Self {
        Self { background, ..self }
    }

    pub fn hover(self, c: Color) -> Self {
        Self { hover: Some(c), ..self }
    }

    pub fn border(self, colors: Vec<Color>, width: f32) -> Self {
        Self { border: Some((colors, width)), ..self }
    }

    /// It shows how much is left until `end`, out of all that it lasts.
    pub fn timer(self, end: Instant, lasts: Duration, color: Color) -> Self {
        Self { timer: Some(Timer { end, lasts, color, corners: self.corners, shape: self.shape }), ..self }
    }

    pub fn on_press(self, m: M) -> Self {
        Self { on_press: Some(m), ..self }
    }

    pub fn other(self, m: M) -> Self {
        Self { other: Some(m), ..self }
    }

    pub fn around<'a>(self, content: impl Into<Element<'a, M>>) -> Element<'a, M>
    where
        M: 'a,
    {
        // On top of the background: what is clipped goes first within the same drawing.
        let timer = self.timer.map(|t| Canvas::new(t).width(Length::Fill).height(Length::Fill));
        let all = Stack::new().push(content);
        let all = match timer {
            Some(t) => all.push_under(t),
            None => all,
        };
        all.push_under(Canvas::new(self).width(Length::Fill).height(Length::Fill)).into()
    }
}

fn fill_style(colors: &[Color], s: Size) -> Style {
    match colors {
        [] => Style::Solid(Color::TRANSPARENT),
        [one] => Style::Solid(*one),
        many => {
            let mut g = Linear::new(Point::ORIGIN, Point::new(s.width, s.height));
            for (i, c) in many.iter().enumerate() {
                g = g.add_stop(i as f32 / (many.len() - 1) as f32, *c);
            }
            Style::Gradient(g.into())
        }
    }
}

impl<M: Clone> canvas::Program<M> for Piece<M> {
    type State = bool;

    fn update(&self, inner: &mut bool, event: &Event, r: Rectangle, cursor: mouse::Cursor) -> Option<Action<M>> {
        let Event::Mouse(event) = event else { return None };
        let now = cursor.is_over(r);
        match event {
            mouse::Event::ButtonPressed(button) if now => {
                let m = match button {
                    mouse::Button::Left => &self.on_press,
                    mouse::Button::Right => &self.other,
                    _ => &None,
                };
                m.clone().map(|m| Action::publish(m).and_capture()).or_else(|| self.opaque.then(Action::capture))
            }
            mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft if self.hover.is_some() && *inner != now => {
                *inner = now;
                Some(Action::request_redraw())
            }
            _ => None,
        }
    }

    fn draw(&self, _: &bool, renderer: &Renderer, _: &IcedTheme, r: Rectangle, cursor: mouse::Cursor) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, r.size());
        let all = Rectangle::with_size(r.size());
        let background = self.hover.filter(|_| cursor.is_over(r)).unwrap_or(self.background);
        if background.a > 0.0 {
            f.fill(&path(self.corners, all, self.shape), background);
        }
        if let Some((colors, width)) = &self.border {
            let m = width / 2.0;
            let inner = Rectangle { x: m, y: m, width: r.width - width, height: r.height - width };
            f.stroke(&path(self.corners, inner, self.shape), Stroke { style: fill_style(colors, r.size()), width: *width, ..Stroke::default() });
        }
        vec![f.into_geometry()]
    }

    fn mouse_interaction(&self, _: &bool, r: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if self.on_press.is_some() && cursor.is_over(r) { mouse::Interaction::Pointer } else { mouse::Interaction::default() }
    }
}

/// Two slanted sides.
struct Slanted(Color);

impl<M> canvas::Program<M> for Slanted {
    type State = ();

    fn draw(&self, (): &(), renderer: &Renderer, _: &IcedTheme, r: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, r.size());
        let (w, h) = (r.width, r.height);
        f.fill(&polygon(&[(h * 0.5, 0.0), (w, 0.0), (w - h * 0.5, h), (0.0, h)]), self.0);
        vec![f.into_geometry()]
    }
}

/// Progress bar and slider: the same drawing, and the second one can be dragged.
struct Fader<F> {
    look: Look,
    value: f32,
    most: f32,
    on_move: F,
}

/// Of the knob of a fader.
const KNOB: Size = Size::new(22.0, 12.0);

impl<M, F: Fn(f32) -> M> canvas::Program<M> for Fader<F> {
    type State = bool;

    fn update(&self, held: &mut bool, event: &Event, r: Rectangle, cursor: mouse::Cursor) -> Option<Action<M>> {
        let Event::Mouse(event) = event else { return None };
        let to = |v: f32| Some(Action::publish((self.on_move)(((v * 2.0).round() / 2.0).clamp(-self.most, self.most))).and_capture());
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) if cursor.is_over(r) => *held = true,
            mouse::Event::CursorMoved { .. } if *held => {}
            mouse::Event::ButtonReleased(_) if *held => {
                *held = false;
                return Some(Action::capture());
            }
            mouse::Event::WheelScrolled { delta } if cursor.is_over(r) => {
                let y = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / 40.0,
                };
                return to(self.value + y * 0.5);
            }
            _ => return None,
        }
        let y = cursor.position()?.y - r.y - KNOB.height / 2.0;
        to(self.most * (1.0 - 2.0 * y / (r.height - KNOB.height)))
    }

    fn draw(&self, _: &bool, renderer: &Renderer, _: &IcedTheme, r: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let (e, c) = (&self.look, &self.look.theme.colors);
        let mut f = Frame::new(renderer, r.size());
        let (middle, center) = (r.height / 2.0, r.width / 2.0);
        let y = middle - self.value / self.most * (r.height - KNOB.height) / 2.0;
        f.fill(&e.path(Rectangle { x: center - 3.0, y: 0.0, width: 6.0, height: r.height }, Shape(3.0, 0.0)), color(c.line));
        // The zero goes from one to the next, as a line across them all.
        f.fill_rectangle(Point::new(0.0, middle - 0.5), Size::new(r.width, 1.0), color(c.line));
        f.fill_rectangle(Point::new(center - 3.0, y.min(middle)), Size::new(6.0, (y - middle).abs()), color(c.accent));
        f.fill(&e.path(Rectangle { x: center - KNOB.width / 2.0, y: y - KNOB.height / 2.0, width: KNOB.width, height: KNOB.height }, Shape(6.0, 3.0)), color(c.accent));
        vec![f.into_geometry()]
    }
}

struct Meter<F> {
    look: Look,
    fraction: f32,
    second: bool,
    on_move: Option<F>,
}

impl<F> Meter<F> {
    fn knob(&self) -> f32 {
        match (self.on_move.is_some(), self.look.theme.windows.corners) {
            (false, _) => 0.0,
            (_, Corners::Round) => 22.0,
            (_, Corners::Cut) => 12.0,
            (_, Corners::Square) => 9.0,
        }
    }
}

impl<M, F: Fn(f32) -> M> canvas::Program<M> for Meter<F> {
    type State = bool;

    fn update(&self, held: &mut bool, event: &Event, r: Rectangle, cursor: mouse::Cursor) -> Option<Action<M>> {
        let on_move = self.on_move.as_ref()?;
        let Event::Mouse(event) = event else { return None };
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) if cursor.is_over(r) => *held = true,
            mouse::Event::CursorMoved { .. } if *held => {}
            mouse::Event::ButtonReleased(_) if *held => {
                *held = false;
                return Some(Action::capture());
            }
            mouse::Event::WheelScrolled { delta } if cursor.is_over(r) => {
                let y = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / 40.0,
                };
                return Some(Action::publish(on_move((self.fraction + y * 0.05).clamp(0.0, 1.0))).and_capture());
            }
            _ => return None,
        }
        let t = self.knob();
        let x = cursor.position()?.x - r.x - t / 2.0;
        Some(Action::publish(on_move((x / (r.width - t)).clamp(0.0, 1.0))).and_capture())
    }

    fn draw(&self, _: &bool, renderer: &Renderer, _: &IcedTheme, r: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let (e, c) = (&self.look, &self.look.theme.colors);
        let mut f = Frame::new(renderer, r.size());
        let height = if self.on_move.is_some() { 8.0 } else { r.height };
        let y = (r.height - height) / 2.0;
        let (one, other) = if self.second { (color(c.second), color(c.accent)) } else { (color(c.accent), color(c.second)) };
        let strip = |width: f32| -> Path {
            let area = Rectangle { x: 0.0, y, width, height };
            if e.theme.windows.corners == Corners::Cut && width > height {
                let k = height * 0.6;
                return polygon(&[(k, y), (width, y), (width - k, y + height), (0.0, y + height)]);
            }
            e.path(area, Shape(height / 2.0, 0.0))
        };
        let t = self.knob();
        let filled = if t > 0.0 { t / 2.0 + self.fraction * (r.width - t) } else { self.fraction * r.width };
        f.fill(&strip(r.width), color(c.line));
        if filled >= 1.0 {
            match e.theme.bar.meters {
                Meters::Plain => f.fill(&strip(filled.max(height)), one),
                Meters::Gradient => {
                    let g = Linear::new(Point::ORIGIN, Point::new(filled, 0.0)).add_stop(0.0, other).add_stop(1.0, one);
                    f.fill(&strip(filled.max(height * 1.5)), g);
                }
                Meters::Blocks => {
                    let mut x = 0.0;
                    while x < filled {
                        f.fill_rectangle(Point::new(x, y), Size::new((filled - x).min(8.0), height), one);
                        // The gaps let the panel show through, not the track.
                        f.fill_rectangle(Point::new(x + 8.0, y), Size::new((filled - x - 8.0).clamp(0.0, 3.0), height), color(c.panel));
                        x += 11.0;
                    }
                }
            }
        }
        if t > 0.0 {
            let area = Rectangle { x: filled - t / 2.0, y: (r.height - 22.0) / 2.0, width: t, height: 22.0 };
            f.fill(&e.path(area, Shape(11.0, 4.0)), color(c.accent));
        }
        vec![f.into_geometry()]
    }

    fn mouse_interaction(&self, _: &bool, r: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if self.on_move.is_some() && cursor.is_over(r) { mouse::Interaction::Pointer } else { mouse::Interaction::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::{Color, Corners, Duration, FONTS, Instant, SMALL, Theme, Timer};

    #[test]
    fn a_timer_runs_out() {
        let now = Instant::now();
        let t = Timer { end: now + Duration::from_secs(5), lasts: Duration::from_secs(10), color: Color::WHITE, corners: Corners::Round, shape: SMALL };
        assert!((t.left(now) - 0.5).abs() < 1e-3);
        assert_eq!((t.left(now + Duration::from_secs(9)), t.left(now - Duration::from_secs(60))), (0.0, 1.0));
    }

    /// The ones offered to the themes of other people.
    #[test]
    fn the_fonts_of_the_gallery_are_here() {
        let plain = |t: &str| t.replace([' ', '-'], "");
        for name in drg_core::gallery::UI_FONTS.iter().chain(&drg_core::gallery::DISPLAY_FONTS) {
            assert!(FONTS.iter().any(|(file, _)| plain(file).starts_with(&plain(name))), "{name}");
        }
    }

    /// Without its file, iced writes with another font and says nothing.
    #[test]
    fn every_theme_brings_its_fonts() {
        let plain = |t: &str| t.replace([' ', '-'], "");
        for folder in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../themes")).unwrap().flatten() {
            let theme = Theme::parse(&std::fs::read_to_string(folder.path().join("theme.toml")).unwrap()).unwrap();
            let display = theme.fonts.display.expect("every theme has its own letters").name;
            for name in [theme.fonts.ui, display] {
                assert!(FONTS.iter().any(|(file, _)| plain(file).starts_with(&plain(&name))), "{}: {name}", theme.title);
            }
        }
    }
}

//! The monitors as they stand on the desk, to drag them and turn them.

use iced::{
    Color, Element, Event, Length, Point, Radians, Rectangle, Renderer, Size, Theme as IcedTheme, Vector,
    alignment, mouse, touch,
    widget::{Action, Canvas, canvas::{self, Frame, Geometry, Path, Stroke, Style, path::Arc}, text},
};

use crate::look::{Look, SMALL, color};

/// The room of one of them, in the units of Hyprland: pixels over scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Area {
    fn overlaps(&self, o: &Self) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }

    /// They share a piece of an edge, so the mouse goes from one to the other.
    fn touches(&self, o: &Self) -> bool {
        let shared = |a: i32, aw: i32, b: i32, bw: i32| (a + aw).min(b + bw) - a.max(b) > 0;
        ((self.x + self.w == o.x || o.x + o.w == self.x) && shared(self.y, self.h, o.y, o.h))
            || ((self.y + self.h == o.y || o.y + o.h == self.y) && shared(self.x, self.w, o.x, o.w))
    }

    fn far(&self, o: &Self) -> i64 {
        let (dx, dy) = (i64::from(self.x - o.x), i64::from(self.y - o.y));
        dx * dx + dy * dy
    }
}

/// Along an edge: where it was, but always beside a good piece of the other one, and
/// lined up with it if it was almost so.
fn along(at: i32, size: i32, other: i32, other_size: i32) -> i32 {
    let least = size.min(other_size) / 4;
    let at = at.clamp(other - size + least, other + other_size - least);
    let near = other_size / 12;
    [other, other + other_size - size, other + (other_size - size) / 2].into_iter().filter(|a| (a - at).abs() <= near).min_by_key(|a| (a - at).abs()).unwrap_or(at)
}

/// The closest place where it touches one of those and covers none.
fn snap(a: Area, placed: &[Area]) -> Area {
    placed
        .iter()
        .flat_map(|p| {
            let (x, y) = (along(a.x, a.w, p.x, p.w), along(a.y, a.h, p.y, p.h));
            [Area { x: p.x - a.w, y, ..a }, Area { x: p.x + p.w, y, ..a }, Area { x, y: p.y - a.h, ..a }, Area { x, y: p.y + p.h, ..a }]
        })
        .filter(|c| !placed.iter().any(|p| p.overlaps(c)))
        .min_by_key(|c| c.far(&a))
        .unwrap_or(a)
}

/// What changes, and whether the rest make way for it or it is the one that finds a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    /// It has another size: it stays, and the others move if they have to.
    Stays(usize),
    /// It was dragged: it goes to the closest free place.
    Moves(usize),
}

/// Leaves them all together, without gaps and without covering one another.
pub fn settle(areas: &[Area], who: Who) -> Vec<Area> {
    let mut all = areas.to_vec();
    let mut left: Vec<usize> = (0..all.len()).collect();
    let mut placed: Vec<Area> = Vec::new();
    let last = match who {
        Who::Stays(n) => {
            left.retain(|i| *i != n);
            placed.extend(all.get(n));
            None
        }
        Who::Moves(n) => {
            left.retain(|i| *i != n);
            (n < all.len()).then_some(n)
        }
    };
    while !left.is_empty() {
        let good = |a: &Area| placed.is_empty() || (placed.iter().any(|p| p.touches(a)) && !placed.iter().any(|p| p.overlaps(a)));
        // First the ones that are well where they are; then the one with the least to move.
        let next = left.iter().position(|i| good(&all[*i]));
        let at = next.or_else(|| (0..left.len()).min_by_key(|at| snap(all[left[*at]], &placed).far(&all[left[*at]]))).unwrap_or(0);
        let n = left.remove(at);
        if next.is_none() {
            all[n] = snap(all[n], &placed);
        }
        placed.push(all[n]);
    }
    if let Some(n) = last {
        all[n] = snap(all[n], &placed);
    }
    all
}

/// With the corner of them all at 0, 0: some programs get lost below that.
pub fn from_zero(areas: &mut [Area]) {
    let (x, y) = (areas.iter().map(|a| a.x).min().unwrap_or(0), areas.iter().map(|a| a.y).min().unwrap_or(0));
    for a in areas {
        (a.x, a.y) = (a.x - x, a.y - y);
    }
}

/// One monitor of the drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub name: String,
    pub label: String,
    pub area: Area,
    /// Quarters of a turn to the right, from how it was made.
    pub turns: u8,
    pub chosen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    Choose(String),
    /// A quarter to the right.
    Turn(String),
    /// Where it was dropped, before finding it a place.
    Drop(String, i32, i32),
}

pub fn drawing<'a, M: 'a>(look: &Look, items: Vec<Item>, height: f32, to: impl Fn(Act) -> M + 'a) -> Element<'a, M> {
    Canvas::new(Plan { look: look.clone(), items, to }).width(Length::Fill).height(height).into()
}

struct Plan<F> {
    look: Look,
    items: Vec<Item>,
    to: F,
}

struct Drag {
    which: usize,
    /// From its corner to the mouse.
    grip: Vector,
    from: Point,
    at: Point,
}

impl Drag {
    /// A click with a little tremble is still a click.
    fn moved(&self) -> bool {
        self.from.distance(self.at) > 4.0
    }
}

/// From the units of Hyprland to those of the drawing.
#[derive(Clone, Copy)]
struct View {
    k: f32,
    dx: f32,
    dy: f32,
}

const BUTTON: f32 = 15.0;

impl View {
    fn of(items: &[Item], room: Size) -> Self {
        let edge = |f: fn(&Area) -> i32| items.iter().map(move |i| f(&i.area));
        let (x0, y0) = (edge(|a| a.x).min().unwrap_or(0) as f32, edge(|a| a.y).min().unwrap_or(0) as f32);
        let (x1, y1) = (edge(|a| a.x + a.w).max().unwrap_or(1) as f32, edge(|a| a.y + a.h).max().unwrap_or(1) as f32);
        let (w, h) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
        // Some air around, to drag them there.
        let k = (room.width * 0.72 / w).min(room.height * 0.82 / h);
        Self { k, dx: (room.width - w * k) / 2.0 - x0 * k, dy: (room.height - h * k) / 2.0 - y0 * k }
    }

    fn rect(self, a: &Area) -> Rectangle {
        // A gap between them, so that two together do not look like one.
        Rectangle { x: a.x as f32 * self.k + self.dx + 2.0, y: a.y as f32 * self.k + self.dy + 2.0, width: (a.w as f32 * self.k - 4.0).max(1.0), height: (a.h as f32 * self.k - 4.0).max(1.0) }
    }

    fn back(self, p: Point) -> (i32, i32) {
        (((p.x - 2.0 - self.dx) / self.k).round() as i32, ((p.y - 2.0 - self.dy) / self.k).round() as i32)
    }
}

/// The button that turns it, in its corner.
fn button(r: Rectangle) -> Point {
    Point::new(r.x + r.width - BUTTON - 7.0, r.y + BUTTON + 7.0)
}

impl<F> Plan<F> {
    fn under(&self, v: View, p: Point) -> Option<(usize, bool)> {
        self.items.iter().enumerate().find_map(|(n, i)| {
            let r = v.rect(&i.area);
            r.contains(p).then(|| (n, button(r).distance(p) <= BUTTON + 2.0))
        })
    }

    /// Where they would all be if it were dropped now.
    fn dropped(&self, v: View, d: &Drag) -> Vec<Area> {
        let mut areas: Vec<Area> = self.items.iter().map(|i| i.area).collect();
        (areas[d.which].x, areas[d.which].y) = v.back(d.at - d.grip);
        settle(&areas, Who::Moves(d.which))
    }

    fn one(&self, f: &mut Frame, item: &Item, r: Rectangle, lit: bool, faint: bool) {
        let c = &self.look.theme.colors;
        let strength = if faint { 0.75 } else { 1.0 };
        let shape = self.look.path(r, SMALL);
        f.fill(&shape, color(if item.chosen { c.line } else { c.raised }).scale_alpha(strength));
        f.stroke(&shape, stroke(color(if item.chosen { c.accent } else { c.muted }), if item.chosen { 2.0 } else { 1.0 }));
        // Its foot, on the side where it is now.
        let (long, thin) = (0.36, 4.0);
        let foot = match item.turns % 4 {
            0 => Rectangle { x: r.x + r.width * (1.0 - long) / 2.0, y: r.y + r.height - thin - 3.0, width: r.width * long, height: thin },
            1 => Rectangle { x: r.x + 3.0, y: r.y + r.height * (1.0 - long) / 2.0, width: thin, height: r.height * long },
            2 => Rectangle { x: r.x + r.width * (1.0 - long) / 2.0, y: r.y + 3.0, width: r.width * long, height: thin },
            _ => Rectangle { x: r.x + r.width - thin - 3.0, y: r.y + r.height * (1.0 - long) / 2.0, width: thin, height: r.height * long },
        };
        f.fill(&Path::rounded_rectangle(foot.position(), foot.size(), 2.0.into()), color(if item.chosen { c.accent } else { c.muted }));
        let b = button(r);
        f.fill(&Path::circle(b, BUTTON), color(if lit { c.accent } else { c.bar }));
        turn(f, b, color(if lit { c.ink } else { c.text }));
        f.fill_text(canvas::Text {
            content: item.label.clone(),
            position: Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0 + 8.0),
            max_width: (r.width - 24.0).max(20.0),
            color: color(c.text),
            size: 15.0.into(),
            font: self.look.font(true),
            align_x: text::Alignment::Center,
            align_y: alignment::Vertical::Center,
            ..canvas::Text::default()
        });
    }
}

fn stroke<'a>(c: Color, width: f32) -> Stroke<'a> {
    Stroke { style: Style::Solid(c), width, line_cap: canvas::LineCap::Round, line_join: canvas::LineJoin::Round, ..Stroke::default() }
}

/// An arrow that goes round to the right.
fn turn(f: &mut Frame, center: Point, c: Color) {
    const R: f32 = 6.5;
    // From the upper right, almost all the way round, to the arrow head.
    let (start, end) = (-0.25_f32, -std::f32::consts::TAU + 0.95);
    let arc = Path::new(|b| b.arc(Arc { center, radius: R, start_angle: Radians(start), end_angle: Radians(end) }));
    f.stroke(&arc, stroke(c, 2.0));
    let tip = Point::new(center.x + R * start.cos(), center.y + R * start.sin());
    let head = Path::new(|b| {
        b.move_to(Point::new(tip.x + 0.8, tip.y - 5.0));
        b.line_to(Point::new(tip.x + 0.8, tip.y + 0.6));
        b.line_to(Point::new(tip.x - 4.8, tip.y + 0.6));
    });
    f.stroke(&head, stroke(c, 2.0));
}

impl<M, F: Fn(Act) -> M> canvas::Program<M> for Plan<F> {
    type State = Option<Drag>;

    fn update(&self, drag: &mut Option<Drag>, event: &Event, r: Rectangle, cursor: mouse::Cursor) -> Option<Action<M>> {
        let v = View::of(&self.items, r.size());
        // Also outside of the drawing: it may be on its way.
        let at = cursor.position().map(|p| Point::new(p.x - r.x, p.y - r.y));
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) | Event::Touch(touch::Event::FingerPressed { .. }) => {
                let p = cursor.position_in(r)?;
                let (which, on_button) = self.under(v, p)?;
                let item = &self.items[which];
                if on_button {
                    return Some(Action::publish((self.to)(Act::Turn(item.name.clone()))).and_capture());
                }
                let corner = v.rect(&item.area).position();
                *drag = Some(Drag { which, grip: p - corner, from: p, at: p });
                Some(Action::publish((self.to)(Act::Choose(item.name.clone()))).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) | Event::Touch(touch::Event::FingerMoved { .. }) => match (drag, at) {
                (Some(d), Some(p)) => {
                    d.at = p;
                    Some(Action::request_redraw().and_capture())
                }
                // The button lights up under the mouse.
                _ => cursor.is_over(r).then(Action::request_redraw),
            },
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. }) => {
                let d = drag.take()?;
                let item = self.items.get(d.which)?;
                if !d.moved() || self.items.len() < 2 {
                    return Some(Action::request_redraw());
                }
                let (x, y) = v.back(d.at - d.grip);
                Some(Action::publish((self.to)(Act::Drop(item.name.clone(), x, y))).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, drag: &Option<Drag>, renderer: &Renderer, _: &IcedTheme, r: Rectangle, cursor: mouse::Cursor) -> Vec<Geometry> {
        let c = &self.look.theme.colors;
        let mut f = Frame::new(renderer, r.size());
        f.fill(&self.look.path(Rectangle::with_size(r.size()), SMALL), color(c.raised).scale_alpha(0.4));
        let v = View::of(&self.items, r.size());
        let drag = drag.as_ref().filter(|d| d.moved() && self.items.len() > 1 && d.which < self.items.len());
        let lit = cursor.position_in(r).filter(|_| drag.is_none()).and_then(|p| self.under(v, p)).and_then(|(n, on)| on.then_some(n));
        let areas = drag.map_or_else(|| self.items.iter().map(|i| i.area).collect(), |d| self.dropped(v, d));
        for (n, (item, area)) in self.items.iter().zip(&areas).enumerate() {
            let place = v.rect(area);
            if drag.is_some_and(|d| d.which == n) {
                // Where it will be when it is let go.
                f.stroke(&self.look.path(place, SMALL), stroke(color(c.accent), 2.0));
            } else {
                self.one(&mut f, item, place, lit == Some(n), false);
            }
        }
        if let Some(d) = drag {
            let item = &self.items[d.which];
            let place = Rectangle::new(d.at - d.grip, v.rect(&item.area).size());
            self.one(&mut f, item, place, false, true);
        }
        vec![f.into_geometry()]
    }

    fn mouse_interaction(&self, drag: &Option<Drag>, r: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if drag.is_some() {
            return mouse::Interaction::Grabbing;
        }
        match cursor.position_in(r).and_then(|p| self.under(View::of(&self.items, r.size()), p)) {
            Some((_, false)) if self.items.len() > 1 => mouse::Interaction::Grab,
            Some(_) => mouse::Interaction::Pointer,
            None => mouse::Interaction::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Area, Who, from_zero, settle};

    const fn a(x: i32, y: i32, w: i32, h: i32) -> Area {
        Area { x, y, w, h }
    }

    fn good(all: &[Area]) {
        for (n, x) in all.iter().enumerate() {
            assert!(!all.iter().enumerate().any(|(m, y)| n != m && x.overlaps(y)), "{all:?}");
            assert!(all.len() == 1 || all.iter().any(|y| x.touches(y)), "{all:?}");
        }
    }

    #[test]
    fn dropped_beside_the_closest() {
        // Almost level with the other: level.
        assert_eq!(settle(&[a(0, 0, 2560, 1440), a(-1700, 60, 1920, 1080)], Who::Moves(1))[1], a(-1920, 0, 1920, 1080));
        // On top of it, towards the lower edge.
        assert_eq!(settle(&[a(0, 0, 2560, 1440), a(300, 1200, 1920, 1080)], Who::Moves(1))[1], a(320, 1440, 1920, 1080));
        // Far away: it comes back.
        good(&settle(&[a(0, 0, 2560, 1440), a(9000, -9000, 1080, 1920)], Who::Moves(1)));
        assert_eq!(settle(&[a(0, 0, 100, 100)], Who::Moves(0)), [a(0, 0, 100, 100)]);
    }

    #[test]
    fn the_rest_make_way() {
        // The one in the middle is turned: the left one stays, the right one comes closer.
        let turned = settle(&[a(0, 0, 1920, 1080), a(1920, 0, 1080, 1920), a(3840, 0, 1920, 1080)], Who::Stays(1));
        assert_eq!(turned, [a(0, 0, 1920, 1080), a(1920, 0, 1080, 1920), a(3000, 0, 1920, 1080)]);
        // And back.
        let back = settle(&[a(0, 0, 1920, 1080), a(1920, 0, 1920, 1080), a(3000, 0, 1920, 1080)], Who::Stays(1));
        assert_eq!(back[2], a(3840, 0, 1920, 1080));
        // The one in the middle goes to the end, and leaves no hole behind.
        let moved = settle(&[a(0, 0, 1000, 1000), a(3100, 10, 1000, 1000), a(2000, 0, 1000, 1000)], Who::Moves(1));
        good(&moved);
        assert_eq!(moved[2].x, 1000);
    }

    #[test]
    fn nothing_below_zero() {
        let mut all = [a(-1920, 200, 1920, 1080), a(0, -100, 2560, 1440)];
        from_zero(&mut all);
        assert_eq!(all, [a(0, 300, 1920, 1080), a(1920, 0, 2560, 1440)]);
    }

    #[test]
    fn wherever_it_is_dropped() {
        for x in (-6000..6000).step_by(700) {
            for y in (-4000..4000).step_by(600) {
                good(&settle(&[a(0, 0, 1920, 1080), a(1920, -400, 1080, 1920), a(x, y, 2560, 1440)], Who::Moves(2)));
            }
        }
    }
}

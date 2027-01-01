//! Alt + Tab. Which windows there are and which one is next is decided in hypr/switcher.lua;
//! here they are only drawn.

use drg_core::apply::run_quiet;
use iced::{
    Alignment::Center,
    Color, ContentFit, Length, Task,
    widget::{Space, column, container, image, row},
};
use shell::{
    apps,
    feeds::{self, Switching},
    icons::{self as ico, icon},
    look::{CONTROL, Shape, color},
    overview::{self, Open},
};

use crate::{
    Message, Panel, Piece, Shell, close_panel, open_panel,
    panels::app_icon,
};

const SHAPE: f32 = 1.6;
const GAP: f32 = 10.0;
/// Around each picture, and the line with its name.
const EDGE: f32 = 10.0;
const NAME: f32 = 34.0;
/// Around them all, and from there to the edge of the screen.
const INSIDE: f32 = 14.0;
const OUTSIDE: f32 = 40.0;

#[derive(Default)]
pub struct State {
    ids: Vec<String>,
    at: usize,
    /// The size of the monitor, and what is known of each window.
    known: Option<((f32, f32), Vec<Open>)>,
}

fn is_open(i: &Shell) -> bool {
    i.open.is_some_and(|(_, p)| p == Panel::Switcher)
}

pub fn go(i: &mut Shell, s: Switching) -> Task<Message> {
    let Some((at, ids)) = s else {
        return if is_open(i) { close_panel(i) } else { Task::none() };
    };
    (i.switcher.at, i.switcher.ids) = (at, ids);
    if is_open(i) {
        return Task::none();
    }
    i.switcher.known = None;
    let closing = close_panel(i);
    let look = Task::perform(feeds::job(overview::open), |o| Message::Switchable(o.flatten()));
    Task::batch([closing.chain(open_panel(i, Panel::Switcher)), look])
}

pub fn fill(i: &mut Shell, known: Option<((f32, f32), Vec<Open>)>) -> Task<Message> {
    // Over before it was known.
    if !is_open(i) {
        return Task::none();
    }
    let Some((screen, all)) = known else { return Task::none() };
    i.window_pictures.retain(|id, _| all.iter().any(|w| w.id == *id));
    i.switcher.known = Some((screen, all));
    // The ones of the last time are in view meanwhile.
    Task::run(overview::pictures(i.switcher.ids.clone()), |(id, h)| Message::WindowPicture(id, h))
}

/// Hyprland does it, as if Alt had been let go there.
pub fn pick(id: Option<String>) {
    let what = match id {
        // It came from Hyprland, but it goes inside a command.
        Some(id) if id.bytes().all(|b| b.is_ascii_alphanumeric()) => format!("require('switcher').pick('{id}')"),
        _ => "require('switcher').cancel".to_owned(),
    };
    std::thread::spawn(move || run_quiet("hyprctl", &["dispatch", &what]));
}

pub fn view(i: &Shell) -> Piece<'_> {
    let outside = i.e.piece(Shape(0.0, 0.0)).on_press(Message::Pick(None));
    let Some((screen, known)) = &i.switcher.known else { return outside.around(Space::new().width(Length::Fill).height(Length::Fill)) };
    let less = (INSIDE + OUTSIDE) * 2.0;
    let (columns, wide) = overview::strip(i.switcher.ids.len(), SHAPE, (screen.0 - less, screen.1 - less), GAP, NAME + EDGE);
    let mut rows = column![].spacing(GAP).align_x(Center);
    for (r, ids) in i.switcher.ids.chunks(columns).enumerate() {
        let tiles = ids.iter().enumerate().map(|(n, id)| tile(i, id, known.iter().find(|w| w.id == *id), wide, r * columns + n == i.switcher.at));
        rows = rows.push(row(tiles).spacing(GAP));
    }
    let card = i.e.card(container(rows).padding(INSIDE));
    outside.around(container(card).center_x(Length::Fill).center_y(Length::Fill))
}

fn tile<'a>(i: &'a Shell, id: &'a str, w: Option<&'a Open>, wide: f32, chosen: bool) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let (inner, tall) = (wide - EDGE * 2.0, wide / SHAPE - EDGE);
    let app = w.and_then(|w| apps::of_window(&i.apps, &w.class));
    let drawing = |size: f32| match app {
        Some(a) => app_icon(i, a, size),
        None => container(icon(ico::APPS, size * 0.8, color(c.muted))).center_x(size).center_y(size).into(),
    };
    let picture: Piece<'a> = match i.window_pictures.get(id) {
        Some(h) => image(h.clone()).width(inner).height(tall).content_fit(ContentFit::Contain).into(),
        None => container(drawing(48.0)).center_x(inner).center_y(tall).into(),
    };
    let title = w.map_or("", |w| if w.title.is_empty() { &w.class } else { &w.title });
    let mut line = row![drawing(20.0), container(e.label(title, 14.0, c.text, chosen)).width(Length::Fill).clip(true)].spacing(8).align_y(Center);
    if let Some(n) = w.and_then(|w| w.workspace) {
        line = line.push(e.label(n.to_string(), 14.0, c.muted, true));
    }
    let all = container(column![picture, container(line).center_y(NAME)]).padding(EDGE).width(wide);
    let frame = if chosen { vec![color(c.accent)] } else { vec![Color::TRANSPARENT] };
    e.piece(CONTROL)
        .fill(if chosen { color(c.raised) } else { Color::TRANSPARENT })
        .hover(color(c.raised))
        .border(frame, 2.0)
        .on_press(Message::Pick(Some(id.to_owned())))
        .around(all)
}

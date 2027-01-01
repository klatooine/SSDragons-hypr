//! What takes the whole screen: all the applications, and the workspaces with their windows.

use drg_core::i18n::t;
use iced::{
    Alignment::Center,
    Color, ContentFit, Length, Padding, Task,
    keyboard::key::Named,
    widget::{Space, Stack, column, container, image, operation, pin, row, scrollable, text::Wrapping},
};
use shell::{
    icons::{self as ico, icon},
    look::{CONTROL, Shape, color},
    overview::{self, Workspace},
};

use crate::{
    Message, Panel, Piece, Shell, found,
    panels::{app_icon, field, gap, matching_exits},
};

const COLUMNS: usize = 7;
const CELL: f32 = 138.0;
const LIST: &str = "apps";
/// Between two workspaces, and the room for the name under each.
const GAP: f32 = 28.0;
const NAME: f32 = 36.0;
const MARGIN: f32 = 50.0;

pub fn apps(i: &Shell) -> Piece<'_> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let hits = found(i);
    let mut rows = column![];
    if hits.is_empty() && !i.apps.is_empty() {
        rows = rows.push(container(e.label(t("There is no application by that name."), 17.0, c.muted, false)).center_x(Length::Fill).padding(40));
    }
    for (r, line) in hits.chunks(COLUMNS).enumerate() {
        let mut cells = row![].height(CELL);
        for n in 0..COLUMNS {
            cells = cells.push(match line.get(n) {
                Some(a) => {
                    // In two lines, if it takes them.
                    let name = e.label(a.name.clone(), 15.0, c.text, false).wrapping(Wrapping::WordOrGlyph).align_x(Center);
                    let name = container(name).max_width(134).height(40).clip(true);
                    let inner = container(column![app_icon(i, a, 64.0), name].spacing(8).align_x(Center)).center_x(Length::Fill).center_y(Length::Fill);
                    let chosen = r * COLUMNS + n == i.chosen;
                    container(e.piece(CONTROL).fill(if chosen { color(c.raised) } else { Color::TRANSPARENT }).hover(color(c.raised)).on_press(Message::Launch((*a).clone())).around(inner)).padding(4).width(Length::Fill).into()
                }
                None => gap(),
            });
        }
        rows = rows.push(cells);
    }
    let knob = color(c.line);
    let bar = scrollable::Scrollbar::new().width(6).scroller_width(6).spacing(8);
    let list = scrollable(rows).id(LIST).height(Length::Fill).direction(scrollable::Direction::Vertical(bar)).style(move |t, s| {
        let mut s = scrollable::default(t, s);
        s.container = container::Style::default();
        s.vertical_rail.background = None;
        s.vertical_rail.border = iced::Border::default();
        s.vertical_rail.scroller = scrollable::Scroller { background: knob.into(), border: iced::Border::default() };
        s
    });
    let search = container(container(field(i, t("Search an application"))).max_width(520)).center_x(Length::Fill);
    let all = column![search, list].spacing(28).max_width(1120);
    container(all).center_x(Length::Fill).height(Length::Fill).padding(Padding { top: 44.0, bottom: 24.0, left: 30.0, right: 30.0 }).into()
}

/// How many go side by side, how wide each one is and how many there are, with the empty one.
fn grid(i: &Shell) -> Option<(usize, f32, usize)> {
    let o = i.overview.as_ref()?;
    let count = o.workspaces.len() + usize::from(o.free.is_some());
    let room = (o.screen.0 - MARGIN * 2.0, o.screen.1 - crate::BAR_HEIGHT as f32 - MARGIN * 2.0);
    let (columns, wide) = overview::grid(count, o.screen.0 / o.screen.1, room, GAP, NAME);
    Some((columns, wide, count))
}

pub fn workspaces(i: &Shell) -> Piece<'_> {
    let (Some(o), Some((columns, wide, _))) = (&i.overview, grid(i)) else { return Space::new().width(Length::Fill).height(Length::Fill).into() };
    let tall = wide * o.screen.1 / o.screen.0;
    let mut tiles: Vec<Piece<'_>> = o.workspaces.iter().enumerate().map(|(n, w)| tile(i, w, (wide, tall), n == i.chosen)).collect();
    if let Some(free) = o.free {
        let c = &i.e.theme.colors;
        let back = color(c.panel);
        let plus = container(i.e.label("+", 44.0, c.muted, false)).center_x(wide - 6.0).center_y(tall - 6.0).style(move |_| container::Style::default().background(back));
        tiles.push(framed(i, plus.into(), t("New").to_owned(), o.workspaces.len() == i.chosen, false, free.to_string()));
    }
    let mut rows = column![].spacing(GAP).align_x(Center);
    let mut line = row![].spacing(GAP);
    let last = tiles.len();
    for (n, tile) in tiles.into_iter().enumerate() {
        line = line.push(tile);
        if (n + 1) % columns == 0 || n + 1 == last {
            rows = rows.push(std::mem::replace(&mut line, row![].spacing(GAP)));
        }
    }
    container(rows).center_x(Length::Fill).center_y(Length::Fill).into()
}

/// The picture with its frame, and the name below.
fn framed<'a>(i: &Shell, picture: Piece<'a>, name: String, chosen: bool, active: bool, target: String) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let frame = if chosen { c.accent } else { c.line };
    let square = Shape(4.0, 0.0);
    let picture = e.piece(square).fill(color(frame)).hover(color(c.accent)).on_press(Message::Leave(target)).around(container(picture).padding(3));
    let name = container(e.label(name, 16.0, if active { c.accent } else { c.text }, true)).center_y(NAME);
    column![picture, name].align_x(Center).into()
}

fn tile<'a>(i: &'a Shell, w: &'a Workspace, (wide, tall): (f32, f32), chosen: bool) -> Piece<'a> {
    let c = &i.e.theme.colors;
    let (wide, tall) = (wide - 6.0, tall - 6.0);
    // One turned on its side leaves room at both sides.
    let (inner_wide, inner_tall) = if w.shape * tall <= wide { (w.shape * tall, tall) } else { (wide, wide / w.shape) };
    let back = color(c.window);
    let wallpaper = i.wallpaper.as_ref().and_then(|f| i.thumbnails.get(f));
    let mut all = Stack::new().width(inner_wide).height(inner_tall);
    all = all.push(match wallpaper {
        Some(h) => Piece::from(image(h.clone()).width(inner_wide).height(inner_tall).content_fit(ContentFit::Cover)),
        None => container(Space::new()).width(inner_wide).height(inner_tall).into(),
    });
    for x in &w.windows {
        let size = (x.size.0 * inner_wide, x.size.1 * inner_tall);
        let content: Piece<'a> = match i.window_pictures.get(&x.id) {
            Some(h) => image(h.clone()).width(size.0).height(size.1).content_fit(ContentFit::Fill).into(),
            None => {
                let fill = color(c.panel);
                container(icon(ico::APPS, 24.0, color(c.muted))).center_x(size.0).center_y(size.1).style(move |_| container::Style::default().background(fill)).into()
            }
        };
        all = all.push(pin(content).x(x.at.0 * inner_wide).y(x.at.1 * inner_tall));
    }
    let picture = container(container(all).clip(true)).center_x(wide).center_y(tall).style(move |_| container::Style::default().background(back));
    let name = w.number.map_or_else(|| w.target.trim_start_matches("name:fixed-").to_owned(), |n| n.to_string());
    framed(i, picture.into(), name, chosen, w.active, w.target.clone())
}

pub fn scroll(line: usize) -> Task<Message> {
    // One line above stays in view.
    operation::scroll_to(LIST, scrollable::AbsoluteOffset { x: 0.0, y: line.saturating_sub(1) as f32 * CELL })
}

fn step(at: usize, count: usize, columns: usize, k: Named) -> usize {
    let last = count.saturating_sub(1);
    match k {
        Named::ArrowLeft => at.saturating_sub(1),
        Named::ArrowRight => (at + 1).min(last),
        Named::ArrowUp => at.checked_sub(columns).unwrap_or(at),
        // To the last one, if the line below is shorter.
        Named::ArrowDown if at / columns < last / columns => (at + columns).min(last),
        _ => at,
    }
}

pub fn key(i: &mut Shell, k: Named) -> Task<Message> {
    if i.open.is_some_and(|(_, p)| p == Panel::Apps) {
        // Enter belongs to the field.
        i.chosen = step(i.chosen, found(i).len(), COLUMNS, k);
        return if k == Named::Enter { Task::none() } else { scroll(i.chosen / COLUMNS) };
    }
    if i.open.is_some_and(|(_, p)| p == Panel::Power) {
        // All in one line.
        let count = matching_exits(&i.q).len();
        i.chosen = step(i.chosen, count, count.max(1), k);
        return Task::none();
    }
    let Some((columns, _, count)) = grid(i) else { return Task::none() };
    if k == Named::Enter {
        let o = i.overview.as_ref();
        let target = o.and_then(|o| o.workspaces.get(i.chosen).map(|w| w.target.clone()).or_else(|| o.free.map(|n| n.to_string())));
        return target.map_or_else(Task::none, |w| Task::done(Message::Leave(w)));
    }
    i.chosen = step(i.chosen, count, columns, k);
    Task::none()
}

/// How each swipe is called.
pub fn swipe_name(name: &str) -> &'static str {
    match name {
        "three_up" => t("3 fingers up"),
        "three_down" => t("3 fingers down"),
        "four_up" => t("4 fingers up"),
        "four_down" => t("4 fingers down"),
        "four_left" => t("4 fingers left"),
        _ => t("4 fingers right"),
    }
}

pub fn job_name(job: &str) -> &'static str {
    match job {
        "apps" => t("All the applications"),
        "workspaces" => t("See all the workspaces"),
        "launcher" => t("Launcher and calculator"),
        "terminal" => t("Drop-down terminal"),
        "maximize" => t("Maximize"),
        "fullscreen" => t("Full screen"),
        "close" => t("Close the window"),
        "notices" => t("Notifications"),
        "settings" => t("Quick settings"),
        _ => t("Nothing"),
    }
}

/// For the help: what it does and how it is done.
pub fn swipes(i: &Shell) -> Vec<(String, String)> {
    let jobs = i.e.settings.gestures();
    let sideways = (t("Workspace beside").to_owned(), t("3 fingers sideways").to_owned());
    std::iter::once(sideways).chain(jobs.iter().filter(|(_, job)| *job != "nothing").map(|(name, job)| (job_name(job).to_owned(), swipe_name(name).to_owned()))).collect()
}

#[cfg(test)]
mod tests {
    use super::{Named, step};

    #[test]
    fn around_the_grid() {
        // Ten in lines of four: 0-3, 4-7, 8-9.
        let go = |at, k| step(at, 10, 4, k);
        assert_eq!((go(0, Named::ArrowLeft), go(0, Named::ArrowUp), go(9, Named::ArrowRight), go(8, Named::ArrowDown)), (0, 0, 9, 8));
        assert_eq!((go(1, Named::ArrowDown), go(7, Named::ArrowDown), go(5, Named::ArrowUp)), (5, 9, 1));
        assert_eq!(step(0, 0, 4, Named::ArrowDown), 0);
    }
}

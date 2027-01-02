//! What is drawn: the sections on the left, the list and, to its right, the details.

use docker::{
    ask::{Ask, Waste},
    link::Closed,
    world::{Container, State, short},
};
use drg_core::i18n::{t, tf};
use iced::{
    Alignment::Center,
    Color, Element, Length, Padding,
    widget::{Space as Empty, column, container, mouse_area, opaque, row, scrollable, stack, text, text_input},
};
use shell::{
    icons::{self as ico, icon},
    look::{CARD, CONTROL, color},
};

use crate::{App, GAP, LIST, Message, Question, ROW, Row, SEARCH, Section, Stage, clean, cleaning, details, say, switch};

pub type Piece<'a> = Element<'a, Message>;

/// From here on, the list and the details fit side by side.
const WIDE: f32 = 980.0;
/// Under this, the sections are only their drawings.
const NARROW: f32 = 720.0;

pub fn window(a: &App) -> Piece<'_> {
    let inside = match &a.stage {
        Stage::Ready => ready(a),
        Stage::Password => alone(a, ico::PADLOCK, t("Your password, to talk to Docker"), t("The same as with sudo. It lasts until this window is closed."), None),
        Stage::Starting => alone(a, ico::CONTAINER, t("Starting Docker..."), "", None),
        Stage::Stopped(why) => alone(a, ico::CONTAINER, t("Docker is stopped"), why, Some((t("Start it"), Message::Again))),
        Stage::Closed(Closed::Missing) => alone(a, ico::CONTAINER, t("Docker is not installed"), t("Tick Docker in the list to have it"), Some((t("Choose"), Message::Install))),
        Stage::Closed(Closed::NotAllowed) => alone(a, ico::PADLOCK, t("Without the password Docker does not answer"), "", Some((t("Try again"), Message::Again))),
        Stage::Closed(Closed::Broken) => alone(a, ico::CONTAINER, t("Something went wrong"), t("The part that talks to Docker has closed."), Some((t("Try again"), Message::Again))),
    };
    let Some(q) = &a.question else { return inside };
    stack![inside, opaque(mouse_area(container(question(a, q)).center(Length::Fill).style(|_| container::Style::default().background(Color::BLACK.scale_alpha(0.45)))).on_press(Message::No))].into()
}

/// When there is only one thing to say.
fn alone<'a>(a: &'a App, drawing: &'static [u8], title: &'a str, about: &'a str, button: Option<(&'static str, Message)>) -> Piece<'a> {
    let c = &a.e.theme.colors;
    let mut all = column![icon(drawing, 44.0, color(c.accent)), a.e.sign(title, 21.0, c.text, true).wrapping(text::Wrapping::Word).align_x(Center)].spacing(14).align_x(Center).max_width(520);
    if !about.is_empty() {
        all = all.push(note(a, about, false).align_x(Center));
    }
    all = all.push(button.map(|(name, m)| container(small_button(a, name, true, m)).padding([6, 0])));
    container(all).center(Length::Fill).padding(24).into()
}

fn question<'a>(a: &'a App, q: &'a Question) -> Piece<'a> {
    let c = &a.e.theme.colors;
    let buttons = row![small_button(a, t("Cancel"), false, Message::No), small_button(a, q.button, true, Message::Yes)].spacing(8);
    let inner = column![a.e.sign(&q.title, 19.0, c.text, true).wrapping(text::Wrapping::WordOrGlyph), scrollable(note(a, &q.text, false)), container(buttons).align_right(Length::Fill)].spacing(16).padding(24);
    // What is behind shows through the panels, but not here.
    let card = a.e.piece(CARD).fill(color(c.panel)).border(vec![color(c.edge)], 1.0).around(inner);
    container(opaque(card)).max_width(480).max_height(420).padding(12).into()
}

fn ready(a: &App) -> Piece<'_> {
    let wide = a.size.width >= WIDE;
    let narrow = a.size.width < NARROW;
    let main: Piece<'_> = match (a.section, a.open) {
        (Section::Space, _) => space(a),
        (_, true) if wide => row![container(list(a)).width(Length::FillPortion(5)), container(details::view(a)).width(Length::FillPortion(6))].spacing(18).into(),
        (_, true) => details::view(a),
        _ => list(a),
    };
    let body = row![sections(a, narrow), container(main).width(Length::Fill).height(Length::Fill)].spacing(if narrow { 12 } else { 22 });
    column![container(body).height(Length::Fill)].push(a.failed.as_ref().map(|f| failed(a, f))).push((!narrow).then(|| keys(a))).spacing(12).padding(if narrow { 12 } else { 20 }).into()
}

fn sections(a: &App, narrow: bool) -> Piece<'_> {
    let (e, c, w) = (&a.e, &a.e.theme.colors, &a.world);
    let mut all = column![].spacing(2).width(if narrow { 48 } else { 190 });
    if !narrow {
        all = all.push(container(e.sign("Docker", 21.0, c.text, true)).padding(Padding { left: 14.0, bottom: 10.0, top: 4.0, ..Padding::ZERO }));
    }
    for s in Section::ALL {
        let (name, drawing, count) = match s {
            Section::Containers => (t("Containers"), ico::CONTAINER, w.containers.len()),
            Section::Images => (t("Images"), ico::LAYERS, w.images.len()),
            Section::Volumes => (t("Volumes"), ico::CYLINDER, w.volumes.len()),
            Section::Networks => (t("Networks"), ico::NETWORK, w.networks.len()),
            Section::Space => (t("Disk space"), ico::DISK, 0),
        };
        let on = s == a.section;
        let col = if on { c.accent } else { c.text };
        let mut cells = row![icon(drawing, 19.0, color(col))].spacing(14).align_y(Center).padding([0, 14]).height(40).width(Length::Fill);
        if !narrow {
            cells = cells.push(container(e.label(name, 16.0, col, true)).width(Length::Fill).clip(true)).push((count > 0).then(|| e.label(count.to_string(), 14.0, c.muted, false)));
        }
        all = all.push(e.piece(CONTROL).fill(if on { color(c.raised) } else { Color::TRANSPARENT }).hover(color(c.raised)).on_press(Message::Go(s)).around(cells));
    }
    all.into()
}

/// The keys, for whoever does not know them yet.
fn keys(a: &App) -> Piece<'_> {
    let c = &a.e.theme.colors;
    let mut all = vec![("j k", t("move"))];
    if a.section == Section::Space {
        all.clear();
    } else {
        all.push(if a.open { ("h", t("close")) } else { ("l", t("open")) });
        if a.section == Section::Containers {
            all.extend([("s", t("start or stop")), ("r", t("restart")), ("o", t("logs")), ("t", t("terminal"))]);
        }
        all.extend([("d", t("remove")), ("/", t("search"))]);
    }
    all.push(("1-5", t("sections")));
    let one = |(key, what): (&'static str, &'static str)| row![a.e.label(key, 13.0, c.accent, true), a.e.label(what, 13.0, c.muted, false)].spacing(6).into();
    row(all.into_iter().map(one)).spacing(18).wrap().into()
}

fn failed<'a>(a: &'a App, text: &'a str) -> Piece<'a> {
    let c = &a.e.theme.colors;
    let close = mouse_area(icon(ico::CLOSE, 16.0, color(c.muted))).on_press(Message::Forget);
    a.e.piece(CONTROL).fill(color(c.raised)).around(row![note(a, text, true), close].spacing(12).align_y(Center).padding([10, 14]))
}

fn list(a: &App) -> Piece<'_> {
    let rows = a.rows();
    let body: Piece<'_> = if rows.is_empty() {
        let text = match (a.q.is_empty(), a.section) {
            (false, _) => t("Nothing by that name."),
            (_, Section::Containers) => t("There are no containers yet. \"sudo docker run\" and \"sudo docker compose up\" make them."),
            (_, Section::Images) => t("There are no images yet."),
            _ => t("There are no volumes yet. Containers keep in them what has to last."),
        };
        container(note(a, text, false)).padding(14).into()
    } else {
        scroll(a, column(rows.into_iter().map(|r| line(a, r))).spacing(GAP)).id(LIST).on_scroll(Message::Moved).height(Length::Fill).into()
    };
    column![search(a), body].spacing(12).into()
}

fn search(a: &App) -> Piece<'_> {
    let (e, c) = (&a.e, &a.e.theme.colors);
    let (ink, muted, accent) = (color(c.text), color(c.muted), color(c.accent));
    let line = text_input(t("Search"), &a.q).id(SEARCH).on_input(Message::Typed).on_submit(Message::Found).size(f32::from(e.theme.fonts.size)).font(e.font(false)).padding(0);
    let line = line.style(move |_, _| text_input::Style { background: Color::TRANSPARENT.into(), border: iced::Border::default(), icon: muted, placeholder: muted, value: ink, selection: accent.scale_alpha(0.4) });
    e.piece(CONTROL).border(vec![color(c.line)], 1.0).around(row![icon(ico::MAGNIFIER, 17.0, muted), line].spacing(12).align_y(Center).padding([0, 14]).height(40))
}

fn line(a: &App, r: Row) -> Piece<'_> {
    let (e, c, w) = (&a.e, &a.e.theme.colors, &a.world);
    let chosen = a.chosen.as_ref() == Some(&r);
    let id = match &r {
        Row::Project(name) => return project(a, name.clone(), chosen),
        Row::One(id) => id.as_str(),
    };
    // With the details beside, or in half a screen, there is only room for the name.
    let roomy = a.size.width >= WIDE && !a.open;
    let unused = || (t("not used").to_owned(), false);
    let used = |n: usize| if n == 0 { unused() } else if n == 1 { (t("1 container").to_owned(), true) } else { (tf("{} containers", &[&n]), true) };
    let cells = match a.section {
        Section::Containers => match w.containers.iter().find(|c| c.id == id) {
            Some(one) => of_container(a, one, roomy),
            None => row![],
        },
        Section::Images => match w.images.iter().find(|i| i.id == id) {
            Some(i) => {
                let name = if i.names.is_empty() { format!("{} ({})", t("Without a name"), short(&i.id)) } else { i.names.join(", ") };
                let (who, on) = used(w.with_image(i).count());
                simple(a, ico::LAYERS, name, on, roomy.then_some(who), say::size(i.size))
            }
            None => row![],
        },
        Section::Volumes => match w.volumes.iter().find(|v| v.name == id) {
            Some(v) => {
                let (who, on) = used(w.with_volume(id).count());
                let size = a.space.as_ref().and_then(|s| s.each.get(id)).map_or_else(|| "...".to_owned(), |n| say::size(*n));
                // Those without a name have a number that is too long.
                simple(a, ico::CYLINDER, if is_number(id) { format!("{} ({})", t("Without a name"), short(id)) } else { v.name.clone() }, on, roomy.then_some(who), size)
            }
            None => row![],
        },
        _ => match w.networks.iter().find(|n| n.id == id) {
            Some(n) => {
                let (who, on) = if n.is_docker_s() { (t("Docker's own").to_owned(), w.with_network(&n.name).next().is_some()) } else { used(w.with_network(&n.name).count()) };
                simple(a, ico::NETWORK, n.name.clone(), on, roomy.then_some(who), n.subnets.first().cloned().unwrap_or_default())
            }
            None => row![],
        },
    };
    let cells = cells.spacing(14).align_y(Center).padding([0, 14]).height(ROW);
    e.piece(CONTROL).fill(if chosen { color(c.raised) } else { Color::TRANSPARENT }).hover(color(c.raised)).on_press(Message::Open(r)).around(cells)
}

pub fn is_number(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

fn simple<'a>(a: &'a App, drawing: &'static [u8], name: String, on: bool, who: Option<String>, figure: String) -> iced::widget::Row<'a, Message> {
    let (e, c) = (&a.e, &a.e.theme.colors);
    row![icon(drawing, 19.0, color(if on { c.accent } else { c.muted })), container(e.label(name, 16.0, c.text, false)).width(Length::Fill).clip(true)]
        .push(who.map(|who| container(e.label(who, 14.0, c.muted, false)).width(140)))
        .push(container(e.label(figure, 14.0, c.muted, false)).align_right(120).clip(true))
}

pub fn dot<'a>(a: &App, s: State) -> Piece<'a> {
    let c = &a.e.theme.colors;
    icon(ico::DOT, 19.0, color(if s.is_bad() { c.alert } else if s.is_on() { c.accent } else { c.muted }))
}

fn of_container<'a>(a: &'a App, one: &'a Container, roomy: bool) -> iced::widget::Row<'a, Message> {
    let (e, c) = (&a.e, &a.e.theme.colors);
    let busy = a.busy.contains(&one.id);
    let load = a.load.get(&one.id).filter(|_| one.state.is_on());
    let cell = |text: String, width: f32| container(e.label(text, 14.0, c.muted, false)).width(width).clip(true);
    let figure = |text: String, width: f32| container(e.label(text, 14.0, c.text, false)).align_right(width);
    let mut cells = row![dot(a, one.state), container(e.label(&one.name, 16.0, c.text, false)).width(Length::Fill).clip(true)];
    // What is wrong matters more than the figures.
    let state = (!matches!(one.state, State::Running)).then(|| say::state(one.state));
    if roomy {
        let out: Vec<_> = one.ports.iter().filter(|p| p.outside.is_some()).map(say::port).collect();
        cells = cells.push(cell(one.image_name().to_owned(), 190.0)).push(cell(out.join("  "), 120.0));
    }
    cells = match (state, load) {
        (Some(state), _) => cells.push(container(e.label(state, 14.0, if one.state.is_bad() { c.alert } else { c.muted }, false)).align_right(if roomy { 180.0 } else { 150.0 }).clip(true)),
        (None, Some((now, before))) => cells.push(figure(before.map_or_else(|| "...".to_owned(), |b| say::percent(now.cpu(&b))), 70.0)).push(figure(say::size(now.memory), if roomy { 96.0 } else { 66.0 })),
        _ => cells,
    };
    cells.push(toggle(a, &[one], busy))
}

/// Starts or stops, without opening anything.
fn toggle<'a>(a: &App, all: &[&Container], busy: bool) -> Piece<'a> {
    let c = &a.e.theme.colors;
    if busy {
        return container(a.e.label("...", 16.0, c.accent, true)).center_x(34).into();
    }
    let on = all.iter().any(|c| c.state.is_on());
    let drawing = container(icon(if on { ico::STOP } else { ico::PLAY }, 18.0, color(c.text))).center(34);
    a.e.piece(CONTROL).hover(color(c.line)).on_press(Message::Do(switch(all))).around(drawing)
}

fn project<'a>(a: &'a App, name: String, chosen: bool) -> Piece<'a> {
    let (e, c) = (&a.e, &a.e.theme.colors);
    let all: Vec<_> = a.world.of_project(&name).collect();
    let on = all.iter().filter(|c| c.state.is_on()).count();
    let alone = name.is_empty();
    let title = if alone { t("On their own").to_owned() } else { name.clone() };
    let busy = all.iter().any(|c| a.busy.contains(&c.id));
    let count = tf("{} of {} running", &[&on, &all.len()]);
    let cells = row![e.label(title, 15.0, c.second, true), e.label(count, 13.0, c.muted, false), Empty::new().width(Length::Fill)].push((!alone).then(|| toggle(a, &all, busy)));
    e.piece(CONTROL).fill(if chosen { color(c.raised) } else { Color::TRANSPARENT }).around(cells.spacing(12).align_y(Center).padding([0, 14]).height(ROW))
}

fn space(a: &App) -> Piece<'_> {
    let (e, c, w) = (&a.e, &a.e.theme.colors, &a.world);
    let mut all = column![e.sign(t("Disk space"), 21.0, c.text, true)].spacing(20);
    let Some(s) = &a.space else { return all.push(note(a, t("Adding up what Docker takes up..."), false)).into() };
    let total = s.images.0 + s.containers.0 + s.volumes.0 + s.build.0;
    all = all.push(e.label(tf("Docker takes up {}.", &[&say::size(total)]), 16.0, c.text, false));
    let stopped = w.containers.iter().any(|c| !c.state.is_on());
    let idle = w.images.iter().any(|i| w.with_image(i).next().is_none());
    let loose = w.volumes.iter().any(|v| w.with_volume(&v.name).next().is_none());
    let parts = [
        (t("Images"), s.images, t("those that no container uses"), Some(Waste::Images), idle),
        (t("Containers"), s.containers, t("those that are stopped"), Some(Waste::Containers), stopped),
        (t("Volumes"), s.volumes, t("those that no container uses"), None, loose),
        (t("Build cache"), s.build, t("what is kept to build faster"), Some(Waste::Build), s.build.1 > 0),
    ];
    for (name, (size, free), which, waste, some) in parts {
        #[expect(clippy::cast_precision_loss, reason = "it is only to be drawn")]
        let part = if total == 0 { 0.0 } else { size as f32 / total as f32 };
        let busy = waste.is_some_and(|w| cleaning(a, w));
        let button: Option<Piece<'_>> = if busy { Some(note(a, t("One moment..."), false).width(Length::Shrink).into()) } else { some.then(|| small_button(a, t("Remove"), false, Message::Question(clean(w, waste)))) };
        let about = if some { tf("{} can be freed: {}", &[&say::size(free), &which]) } else { t("Nothing to clean").to_owned() };
        let words = column![row![e.label(name, 16.0, c.text, true), Empty::new().width(Length::Fill), e.label(say::size(size), 16.0, c.text, false)], e.meter(part, false, 8.0), note(a, about, false)].spacing(8).width(Length::Fill);
        all = all.push(row![words, container(button).align_right(110)].spacing(18).align_y(Center));
    }
    scroll(a, all.padding(Padding { right: 14.0, top: 4.0, ..Padding::ZERO })).height(Length::Fill).into()
}

pub fn scroll<'a>(a: &App, inner: impl Into<Piece<'a>>) -> scrollable::Scrollable<'a, Message> {
    let knob = color(a.e.theme.colors.line);
    scrollable(inner).width(Length::Fill).direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(6).scroller_width(6).spacing(6))).style(move |t, s| {
        let mut s = scrollable::default(t, s);
        s.container = container::Style::default();
        s.vertical_rail.background = None;
        s.vertical_rail.border = iced::Border::default();
        s.vertical_rail.scroller = scrollable::Scroller { background: knob.into(), border: iced::Border::default() };
        s
    })
}

pub fn note<'a>(a: &App, t: impl text::IntoFragment<'a>, alert: bool) -> text::Text<'a, iced::Theme> {
    let c = &a.e.theme.colors;
    a.e.label(t, 15.0, if alert { c.alert } else { c.muted }, false).wrapping(text::Wrapping::WordOrGlyph).width(Length::Fill)
}

pub fn small_button<'a>(a: &App, name: impl text::IntoFragment<'a>, active: bool, m: Message) -> Piece<'a> {
    let c = &a.e.theme.colors;
    a.e.button(container(a.e.label(name, 15.0, if active { c.ink } else { c.text }, true)).padding([0, 14]).center_y(38), active, m)
}

/// The order that fits how it is now.
pub fn main_order(one: &Container) -> (&'static str, Ask) {
    if one.state.is_on() { (t("Stop"), Ask::Stop(one.id.clone())) } else { (t("Start"), Ask::Start(one.id.clone())) }
}

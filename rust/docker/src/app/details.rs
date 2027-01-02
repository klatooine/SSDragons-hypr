//! All there is to say about the one that is open.

use docker::{
    ask::Ask,
    world::{Container, State, short},
};
use drg_core::i18n::{t, tf};
use iced::{
    Alignment::Center,
    Font, Length, Padding,
    font::{Family, Weight},
    widget::{Space as Empty, column, container, row, text},
};
use shell::{
    icons::{self as ico, icon},
    look::{CONTROL, color},
};

use crate::{
    App, Message, Row, Section, Tab, say,
    view::{self, Piece, dot, main_order, note, scroll, small_button},
};

const MONO: Font = Font { family: Family::Name("JetBrains Mono"), weight: Weight::Medium, ..Font::DEFAULT };

pub fn view(a: &App) -> Piece<'_> {
    let Some(Row::One(id)) = &a.chosen else { return Empty::new().into() };
    let w = &a.world;
    let inner = match a.section {
        Section::Containers => a.container().map(|one| of_container(a, one)),
        Section::Images => w.images.iter().find(|i| i.id == *id).map(|i| {
            let mut all = vec![
                (t("Identifier"), vec![short(&i.id).to_owned()]),
                (t("Size"), vec![say::size(i.size)]),
                (t("Made"), vec![say::ago(i.created)]),
                (t("Used by"), names(w.with_image(i))),
            ];
            if i.names.len() > 1 {
                all.insert(0, (t("Names"), i.names.clone()));
            }
            thing(a, i.names.first().cloned().unwrap_or_else(|| t("Without a name").to_owned()), all)
        }),
        Section::Volumes => w.volumes.iter().find(|v| v.name == *id).map(|v| {
            let size = a.space.as_ref().and_then(|s| s.each.get(id)).map_or_else(|| "...".to_owned(), |n| say::size(*n));
            let mut all = vec![(t("Size"), vec![size]), (t("Made"), vec![say::ago(say::seconds(&v.created))]), (t("Used by"), names(w.with_volume(id))), (t("Folder"), vec![v.folder.clone()])];
            if v.driver != "local" {
                all.push((t("Driver"), vec![v.driver.clone()]));
            }
            if view::is_number(&v.name) {
                all.push((t("Identifier"), vec![v.name.clone()]));
            }
            thing(a, if view::is_number(&v.name) { t("Without a name").to_owned() } else { v.name.clone() }, all)
        }),
        _ => w.networks.iter().find(|n| n.id == *id).map(|n| {
            let mut all = vec![(t("Driver"), vec![n.driver.clone()]), (t("Addresses"), n.subnets.clone()), (t("This computer"), n.gateways.clone()), (t("Used by"), names(w.with_network(&n.name))), (t("Made"), vec![say::ago(say::seconds(&n.created))])];
            if n.internal {
                all.push((t("Internet"), vec![t("No, it is closed to the outside").to_owned()]));
            }
            thing(a, n.name.clone(), all)
        }),
    };
    let inner = container(inner).padding(18).width(Length::Fill).height(Length::Fill);
    a.e.piece(CONTROL).border(vec![color(a.e.theme.colors.line)], 1.0).around(inner)
}

fn names<'a>(all: impl Iterator<Item = &'a Container>) -> Vec<String> {
    let all: Vec<_> = all.map(|c| c.name.clone()).collect();
    if all.is_empty() { vec![t("No container").to_owned()] } else { all }
}

fn close<'a>(a: &App) -> Piece<'a> {
    let c = &a.e.theme.colors;
    a.e.piece(CONTROL).hover(color(c.raised)).on_press(Message::Close).around(container(icon(ico::CLOSE, 17.0, color(c.muted))).center(34))
}

fn title<'a>(a: &App, name: String) -> Piece<'a> {
    container(a.e.sign(name, 19.0, a.e.theme.colors.text, true)).width(Length::Fill).clip(true).into()
}

/// A name on the left and, on the right, a line for each thing.
fn fact<'a>(a: &App, name: &'static str, all: Vec<String>) -> Option<Piece<'a>> {
    let c = &a.e.theme.colors;
    let lines: Vec<Piece<'a>> = all.into_iter().filter(|l| !l.is_empty()).map(|l| a.e.label(l, 15.0, c.text, false).wrapping(text::Wrapping::WordOrGlyph).width(Length::Fill).into()).collect();
    (!lines.is_empty()).then(|| row![container(a.e.label(name, 15.0, c.muted, false)).width(130), column(lines).spacing(4).width(Length::Fill)].spacing(12).into())
}

/// What is not a container.
fn thing<'a>(a: &App, name: String, facts: Vec<(&'static str, Vec<String>)>) -> Piece<'a> {
    let facts = facts.into_iter().filter_map(|(name, all)| fact(a, name, all));
    let busy = matches!(&a.chosen, Some(Row::One(id)) if a.busy.contains(id));
    let remove = if busy { Some(note(a, t("One moment..."), false).into()) } else { a.remove().map(|q| small_button(a, t("Remove"), false, Message::Question(q))) };
    column![row![title(a, name), close(a)].align_y(Center).spacing(8), scroll(a, column(facts).spacing(12)).height(Length::Shrink)].push(remove).spacing(18).into()
}

fn of_container<'a>(a: &'a App, one: &'a Container) -> Piece<'a> {
    let (e, c) = (&a.e, &a.e.theme.colors);
    let buttons: Piece<'_> = if a.busy.contains(&one.id) {
        container(note(a, t("One moment..."), false)).center_y(38).into()
    } else {
        let (name, ask) = main_order(one);
        let mut all = vec![small_button(a, name, !one.state.is_on(), Message::Do(vec![ask]))];
        if one.state.is_on() {
            all.push(small_button(a, t("Restart"), false, Message::Do(vec![Ask::Restart(one.id.clone())])));
        }
        if matches!(one.state, State::Running | State::Unhealthy) {
            all.push(small_button(a, t("Terminal"), false, Message::Terminal(one.id.clone())));
        }
        all.extend(a.remove().map(|q| small_button(a, t("Remove"), false, Message::Question(q))));
        row(all).spacing(8).wrap().into()
    };
    let tab = |name, which| {
        let on = a.tab == which;
        let words = container(e.label(name, 15.0, if on { c.accent } else { c.muted }, true)).padding([0, 12]).center_y(34);
        e.piece(CONTROL).fill(color(if on { c.raised } else { c.raised.with_alpha(0) })).hover(color(c.raised)).on_press(Message::Tab(which)).around(words)
    };
    let mut tabs = row![tab(t("Overview"), Tab::About), tab(t("Logs"), Tab::Logs), Empty::new().width(Length::Fill)].spacing(4).align_y(Center);
    let inner = match a.tab {
        Tab::About => about(a, one),
        Tab::Logs => {
            tabs = tabs.push(a.logs.as_ref().filter(|l| !l.is_empty()).map(|l| small_button(a, t("Copy"), false, Message::Copy(l.clone()))));
            logs(a)
        }
    };
    column![row![dot(a, one.state), title(a, one.name.clone()), close(a)].align_y(Center).spacing(8), buttons, tabs, inner].spacing(14).into()
}

fn logs(a: &App) -> Piece<'_> {
    let c = &a.e.theme.colors;
    match a.logs.as_deref() {
        None => note(a, t("One moment..."), false).into(),
        Some("") => note(a, t("It has not written anything."), false).into(),
        // It follows the last line, unless somebody goes up to read.
        Some(l) => scroll(a, text(l).font(MONO).size(13).color(color(c.text)).wrapping(text::Wrapping::WordOrGlyph).width(Length::Fill)).anchor_bottom().height(Length::Fill).into(),
    }
}

fn about<'a>(a: &'a App, one: &'a Container) -> Piece<'a> {
    let (e, c) = (&a.e, &a.e.theme.colors);
    let d = a.details.as_ref().filter(|d| d.id == one.id);
    let mut all = column![].spacing(12);
    let since = d.map(|d| if one.state.is_on() { &d.started } else { &d.ended }).filter(|t| !t.is_empty()).map(|d| say::seconds(d));
    let state = since.map_or_else(|| say::state(one.state), |then| {
        let time = say::since(then, jiff::Timestamp::now().as_second());
        if one.state.is_on() { tf("{}, for {}", &[&say::state(one.state), &time]) } else { tf("{}, {} ago", &[&say::state(one.state), &time]) }
    });
    let mut facts = vec![(t("State"), vec![state]), (t("Image"), vec![one.image_name().to_owned()])];
    if let Some((now, before)) = a.load.get(&one.id).filter(|_| one.state.is_on()) {
        facts.push((t("Processor"), before.iter().map(|b| say::percent(now.cpu(b))).collect()));
        facts.push((t("Memory"), vec![tf("{} of {}", &[&say::size(now.memory), &say::size(now.limit)])]));
        facts.push((t("Network"), vec![tf("{} received, {} sent", &[&say::size(now.down), &say::size(now.up)])]));
    }
    all = all.push(column(facts.into_iter().filter_map(|(name, v)| fact(a, name, v))).spacing(12));
    if !one.ports.is_empty() {
        let ports = one.ports.iter().map(|p| match p.outside.filter(|_| p.kind == "tcp") {
            Some(out) => small_button(a, say::port(p), false, Message::Web(out)),
            None => container(e.label(say::port(p), 15.0, c.text, false)).center_y(38).into(),
        });
        all = all.push(row![container(e.label(t("Ports"), 15.0, c.muted, false)).width(130).center_y(38), row(ports).spacing(10).wrap()].spacing(12));
    }
    let Some(d) = d else { return scroll(a, all).height(Length::Fill).into() };
    let mounts = d.mounts.iter().map(|m| format!("{} → {}{}", if view::is_number(&m.from) { short(&m.from) } else { &m.from }, m.to, if m.read_only { format!(" ({})", t("read only")) } else { String::new() }));
    let restart = match d.restart.as_str() {
        "always" => t("Always"),
        "unless-stopped" => t("Yes, unless it is stopped"),
        "on-failure" => t("If it fails"),
        _ => t("No"),
    };
    let more = [
        (t("Error"), vec![d.failed.clone()]),
        (t("Networks"), d.networks.iter().map(|(name, ip)| format!("{name}  {ip}").trim_end().to_owned()).collect()),
        (t("Volumes"), mounts.collect()),
        (t("Command"), vec![d.command.clone()]),
        (t("Starts again"), vec![restart.to_owned()]),
        (t("Made"), vec![say::ago(one.created)]),
        (t("Identifier"), vec![short(&one.id).to_owned()]),
    ];
    all = all.push(column(more.into_iter().filter_map(|(name, v)| fact(a, name, v))).spacing(12));
    if !d.variables.is_empty() {
        // There are often passwords among them.
        let button = small_button(a, if a.show_values { t("Hide the values") } else { t("Show the values") }, false, Message::ShowValues);
        let lines = d.variables.iter().map(|(name, value)| {
            let line = if a.show_values { format!("{name}={value}") } else { name.clone() };
            text(line).font(MONO).size(13).color(color(c.text)).wrapping(text::Wrapping::WordOrGlyph).width(Length::Fill).into()
        });
        all = all.push(row![e.label(t("Variables"), 15.0, c.muted, false), Empty::new().width(Length::Fill), button].align_y(Center)).push(column(lines).spacing(4));
    }
    scroll(a, all.padding(Padding { right: 8.0, ..Padding::ZERO })).height(Length::Fill).into()
}

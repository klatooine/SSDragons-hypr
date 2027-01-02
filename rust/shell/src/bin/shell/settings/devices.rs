//! Settings, Devices, All: what is plugged in, and a way to each.

use drg_core::i18n::t;
use iced::{
    Length, Task,
    widget::{column, container, row},
};
use shell::{
    feeds::job,
    icons::{self as ico, icon},
    look::{CONTROL, color},
    printers,
};

use super::{Opt, Section, card, headset, inset, lights, mouse, send, whole};
use crate::{Message, Piece, Shell, panels::gap};

pub fn look(i: &Shell) -> Task<Message> {
    // The list of CUPS takes a moment the first time.
    let printers = Task::perform(job(|| printers::added().unwrap_or_default()), |p| p.map_or(Message::Nothing, |p| send(super::Event::Queues(p.into_iter().map(|q| q.name).collect()))));
    Task::batch([mouse::look(i), printers])
}

pub fn view<'a>(i: &Shell) -> Piece<'a> {
    let (e, c, s) = (&i.e, &i.e.theme.colors, &i.set);
    let mut all: Vec<(Section, &'static [u8], String, String)> = Vec::new();
    if let Some(name) = s.mouse.name() {
        let battery = i.mouse.map(|m| format!("{}%", m.percent));
        let dpi = mouse::now(i, Opt::Dpi).map(|d| format!("{d} DPI"));
        all.push((Section::Mouse, ico::MOUSE, name.to_owned(), battery.into_iter().chain(dpi).collect::<Vec<_>>().join(" · ")));
    }
    if let Some(h) = headset::known(i) {
        all.push((Section::Headset, ico::HEADPHONES, h.name.clone(), headset::summary(h)));
    }
    let code = &i.e.settings.keyboard;
    let layout = s.now.layouts.iter().find(|(k, _)| k == code).map_or_else(|| code.clone(), |(_, name)| name.clone());
    all.push((Section::Keyboard, ico::KEYBOARD, t("Keyboard").to_owned(), layout));
    if i.touchpad {
        all.push((Section::Touchpad, ico::TOUCHPAD, t("Touchpad").to_owned(), String::new()));
    }
    if i.lights.is_some() {
        all.push((Section::Lights, ico::SUN, t("Lights").to_owned(), lights::word(i.e.settings.lights)));
    }
    for name in &s.queues {
        all.push((Section::Printers, ico::PRINTER, name.clone(), t("Printer").to_owned()));
    }
    let tile = |(to, drawing, name, about): &(Section, &'static [u8], String, String)| -> Piece<'a> {
        let words = column![e.label(name.clone(), 16.0, c.text, true), e.label(if about.is_empty() { " ".to_owned() } else { about.clone() }, 14.0, c.muted, false)].spacing(2);
        let cells = column![icon(drawing, 26.0, color(c.accent)), container(words).width(Length::Fill).clip(true)].spacing(12).padding(16);
        e.piece(CONTROL).fill(color(c.raised).scale_alpha(0.4)).hover(color(c.raised)).on_press(send(super::Event::Go(*to))).around(cells)
    };
    let mut rows = column![].spacing(10);
    for pair in all.chunks(2) {
        rows = rows.push(row![tile(&pair[0]), pair.get(1).map_or_else(gap, tile)].spacing(10));
    }
    column![whole(i, Opt::Devices, rows), card(i, vec![inset(mouse::add(i))].into_iter().chain(i.lights.is_none().then(|| inset(lights::add(i)))).collect())].spacing(16).into()
}

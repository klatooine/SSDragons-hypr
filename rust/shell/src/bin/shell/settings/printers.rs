//! Settings, Printers.

use drg_core::i18n::{t, tf};
use iced::{
    Alignment::Center,
    Color, Length, Padding, Task,
    widget::{column, container, row},
};
use shell::{
    feeds::job,
    icons::{self as ico, icon},
    look::{CONTROL, color},
    printers::{self, Failed, Found, Printers, Queue, Trouble},
};

use super::{in_terminal, note, send, title};
use crate::{
    Message, Piece, Shell,
    panels::{rule, small_button},
};

const MORE: &[&str] = &[printers::MORE];

#[derive(Default)]
pub struct State {
    /// `None`: not known yet.
    now: Option<Printers>,
    /// The one that is open, by the name CUPS gives it.
    open: Option<String>,
    /// The one something is being done with: that name, or the address of one around.
    busy: Option<String>,
    /// What there is to say about one of them, and whether it is bad.
    said: Option<(String, String, bool)>,
}

impl State {
    /// Whoever comes back finds the ones of the last time, and what was being done.
    pub fn closed(&mut self) {
        (self.open, self.said) = (None, None);
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    Now(Printers),
    /// Opens one, or closes it.
    Open(String),
    Add(Found),
    Remove(String),
    Default(String),
    Resume(String),
    Cancel(String),
    Test(String),
    /// Which one, how it went and what there is now.
    Done(String, Result<&'static str, Failed>, Option<Vec<Queue>>),
}

fn tell(e: Event) -> Message {
    send(super::Event::Printers(e))
}

/// One thing at a time. `good` is what is said if it goes well.
fn work(s: &mut State, who: String, good: &'static str, job_of: impl FnOnce(&str) -> Result<(), Failed> + Send + 'static) -> Task<Message> {
    if s.busy.is_some() {
        return Task::none();
    }
    (s.busy, s.said) = (Some(who.clone()), None);
    let all = move || {
        let r = job_of(&who).map(|()| good);
        Event::Done(who, r, printers::added())
    };
    Task::perform(job(all), |e| e.map_or(Message::Nothing, tell))
}

pub fn update(s: &mut State, event: Event) -> Task<Message> {
    match event {
        Event::Now(now) => s.now = Some(now),
        Event::Open(who) => {
            s.said = None;
            s.open = (s.open.as_ref() != Some(&who)).then_some(who);
        }
        Event::Add(p) => return work(s, p.uri.clone(), "", move |_| printers::add(&p)),
        Event::Remove(id) => return work(s, id, "", printers::remove),
        Event::Default(id) => return work(s, id, "", printers::make_default),
        Event::Resume(id) => return work(s, id, "", printers::resume),
        Event::Cancel(id) => return work(s, id, "", printers::cancel),
        Event::Test(id) => return work(s, id, t("The test page is on its way."), printers::test_page),
        Event::Done(who, how, queues) => {
            s.busy = None;
            if let (Some(now), Some(queues)) = (&mut s.now, queues) {
                now.renew(queues);
            }
            s.said = match how {
                Ok("") => None,
                Ok(good) => Some((who, good.to_owned(), false)),
                Err(e) => Some((who, why(e).to_owned(), true)),
            };
        }
    }
    Task::none()
}

fn why(e: Failed) -> &'static str {
    match e {
        Failed::NotAllowed => t("Only someone who can use sudo can change the printers."),
        Failed::NoAnswer => t("It does not answer. Is it on and near?"),
        Failed::NoDriver => t("There is no driver for it here. Below, the other settings let you choose one."),
        Failed::Other => t("It could not be done. The other settings, below, may say why."),
    }
}

pub fn view(i: &Shell) -> Piece<'_> {
    let s = &i.set.printers;
    let label = |text: &'static str| i.e.label(text, 16.0, i.e.theme.colors.muted, false);
    let mut all = column![title(i, t("Printers"))].spacing(16);
    let Some(now) = &s.now else { return all.push(note(i, t("Looking for printers..."), false)).into() };
    if !now.there {
        return all.push(in_terminal(i, t("Printing is not installed"), t("Tick the printers in the list to have it"), t("Choose"), crate::APPS)).into();
    }
    if now.added.is_empty() {
        all = all.push(note(i, t("There is none yet. Choose yours below to add it."), false));
    } else {
        all = all.push(column(now.added.iter().map(|q| added(i, q))).spacing(2));
    }
    all = all.push(rule(i)).push(label(t("Around")));
    if !now.around.is_empty() {
        all = all.push(column(now.around.iter().map(|p| around(i, p))).spacing(2));
    }
    // The old ones take longer to show up.
    all = all.push(if now.looking {
        note(i, t("Looking for printers..."), false)
    } else if now.around.is_empty() {
        note(i, t("No other printer is in sight. Turn it on, and connect it to the same network as this computer or with its cable: it will show up here."), false)
    } else {
        note(i, t("The ones that you turn on or plug in show up here on their own."), false)
    });
    if std::path::Path::new(printers::MORE).exists() {
        all = all.push(rule(i)).push(in_terminal(i, t("Other settings"), t("Add one by its address, choose its driver or see what waits"), t("Open"), MORE));
    }
    all.into()
}

/// A row that opens with a click, and what there is inside.
fn line<'a>(i: &Shell, who: &str, name: String, about: String, mark: (bool, bool), more: impl FnOnce() -> Piece<'a>) -> Piece<'a> {
    let (e, c, s) = (&i.e, &i.e.theme.colors, &i.set.printers);
    let (active, alert) = mark;
    let col = if active { c.accent } else { c.text };
    let is_open = s.open.as_deref() == Some(who);
    let cells = row![icon(ico::PRINTER, 20.0, color(col)), container(e.label(name, 16.0, col, active)).width(Length::Fill).clip(true), container(e.label(about, 14.0, if alert { c.alert } else { c.muted }, false)).max_width(230).clip(true)];
    let cells = cells.spacing(14).align_y(Center).padding([0, 14]).height(46);
    let top = e.piece(CONTROL).fill(if is_open { color(c.raised) } else { Color::TRANSPARENT }).hover(color(c.raised)).on_press(tell(Event::Open(who.to_owned()))).around(cells);
    // What was said about one that is no longer open stays in its place.
    let said = said(i, who);
    if !is_open && said.is_none() && s.busy.as_deref() != Some(who) {
        return top;
    }
    let mut inner = column![].push(said).spacing(10);
    if s.busy.as_deref() == Some(who) {
        inner = inner.push(note(i, t("One moment..."), false));
    } else if is_open {
        inner = inner.push(more());
    }
    e.piece(CONTROL).fill(color(c.raised)).around(column![top, container(inner).padding(Padding { left: 48.0, right: 14.0, bottom: 14.0, top: 4.0 })])
}

fn added<'a>(i: &Shell, q: &Queue) -> Piece<'a> {
    let (state, alert) = match (q.state, q.trouble) {
        (_, Some(Trouble::Away)) => (t("It does not answer"), true),
        (_, Some(Trouble::Jam)) => (t("Paper jam"), true),
        (_, Some(Trouble::Paper)) => (t("Out of paper"), true),
        (_, Some(Trouble::Open)) => (t("It has a door open"), true),
        (_, Some(Trouble::NoInk)) => (t("Out of ink or toner"), true),
        (printers::State::Paused, _) => (t("Paused"), true),
        (_, Some(Trouble::LowInk)) => (t("Low on ink or toner"), false),
        (printers::State::Printing, _) => (t("Printing"), false),
        (printers::State::Ready, _) if q.is_default => (t("Default"), false),
        (printers::State::Ready, _) => ("", false),
    };
    line(i, &q.id, q.name.clone(), state.to_owned(), (q.is_default, alert), || {
        let button = |name: &'static str, on: bool, e: fn(String) -> Event| small_button(i, name, on, tell(e(q.id.clone())));
        let mut buttons: Vec<Piece<'a>> = Vec::new();
        if q.state == printers::State::Paused {
            buttons.push(button(t("Resume"), true, Event::Resume));
        } else {
            buttons.push(button(t("Print a test page"), false, Event::Test));
        }
        if q.waiting > 0 {
            buttons.push(button(t("Cancel what waits"), false, Event::Cancel));
        }
        if !q.is_default {
            buttons.push(button(t("Make it the default"), false, Event::Default));
        }
        buttons.push(button(t("Remove"), false, Event::Remove));
        let waiting = match q.waiting {
            0 => None,
            1 => Some(t("1 document waits").to_owned()),
            n => Some(tf("{} documents wait", &[&n])),
        };
        let about: Vec<String> = [(!q.location.is_empty()).then(|| q.location.clone()), waiting].into_iter().flatten().collect();
        column![].push((!about.is_empty()).then(|| note(i, about.join(" · "), false))).push(row(buttons).spacing(8).wrap()).spacing(10).into()
    })
}

/// With its button in view: there is nothing else to do with it.
fn around<'a>(i: &Shell, p: &Found) -> Piece<'a> {
    let (e, c, s) = (&i.e, &i.e.theme.colors, &i.set.printers);
    let about = match (p.cable, p.about.is_empty()) {
        (true, _) => t("With a cable").to_owned(),
        (_, true) => t("In the network").to_owned(),
        _ => p.about.clone(),
    };
    let about = container(e.label(about, 14.0, c.muted, false)).max_width(200).clip(true);
    let what: Piece<'_> = if s.busy.as_ref() == Some(&p.uri) { container(note(i, t("One moment..."), false)).width(110).into() } else { small_button(i, t("Add"), false, tell(Event::Add(p.clone()))) };
    let cells = row![icon(ico::PRINTER, 20.0, color(c.text)), container(e.label(p.name.clone(), 16.0, c.text, false)).width(Length::Fill).clip(true), about, what].spacing(14).align_y(Center).padding(Padding { left: 14.0, ..Padding::ZERO }).height(50);
    column![cells].push(said(i, &p.uri).map(|s| container(s).padding(Padding { left: 48.0, bottom: 10.0, ..Padding::ZERO }))).into()
}

/// What there is to say about that one.
fn said<'a>(i: &Shell, who: &str) -> Option<Piece<'a>> {
    i.set.printers.said.as_ref().filter(|(w, ..)| w == who).map(|(_, text, bad)| note(i, text.clone(), *bad))
}

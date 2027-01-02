//! Settings, Applications: web pages that open as one more application.

use std::path::Path;

use drg_core::{
    i18n::t,
    paths::Paths,
    webapps::{self, Failed, WebApp},
};
use iced::{
    Alignment::Center,
    Color, Length, Padding, Task,
    widget::{column, container, row},
};
use shell::{
    feeds::job,
    icons::{self as ico, icon},
    look::{CONTROL, color},
};

use super::{note, options::Opt, send};
use crate::{
    Message, Piece, Shell,
    panels::{entry, small_button},
};

const NAME: &str = "web-name";
const ADDRESS: &str = "web-address";

#[derive(Default)]
pub struct State {
    now: Vec<WebApp>,
    name: String,
    address: String,
    /// The one that is open, by its id.
    open: Option<String>,
    busy: bool,
    /// What went wrong, and with which one; without one, with what was typed.
    failed: Option<(Option<String>, &'static str)>,
}

impl State {
    pub fn closed(&mut self) {
        (self.name, self.address, self.open, self.failed) = (String::new(), String::new(), None, None);
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    Look,
    Now(Vec<WebApp>),
    Name(String),
    Address(String),
    /// From the name to the address.
    Next,
    Add,
    /// Opens the row of one, or closes it.
    Row(String),
    Start(String),
    Remove(WebApp),
    /// What there is now, which one it was about and how it went.
    Done(Vec<WebApp>, Option<String>, Option<&'static str>),
}

fn tell(e: Event) -> Message {
    send(super::Event::WebApps(e))
}

pub fn look() -> Task<Message> {
    Task::done(tell(Event::Look))
}

fn why(e: Failed) -> &'static str {
    match e {
        Failed::BadName => t("That name will not do."),
        Failed::BadAddress => t("That is not the address of a web page."),
        Failed::Taken => t("There is already one with that name."),
        Failed::Open => t("It is open. Close it first."),
        Failed::Other(e) => {
            eprintln!("{e}");
            t("It could not be done.")
        }
    }
}

fn work(s: &mut State, paths: &Paths, who: Option<String>, what: impl FnOnce(&Paths) -> Result<(), Failed> + Send + 'static) -> Task<Message> {
    if s.busy {
        return Task::none();
    }
    (s.busy, s.failed) = (true, None);
    let paths = paths.clone();
    let all = move || {
        let error = what(&paths).err().map(why);
        Event::Done(webapps::all(&paths), who, error)
    };
    Task::perform(job(all), |e| e.map_or(Message::Nothing, tell))
}

pub fn update(s: &mut State, paths: &Paths, event: Event) -> Task<Message> {
    match event {
        Event::Look => {
            let paths = paths.clone();
            return Task::perform(job(move || webapps::all(&paths)), |all| all.map_or(Message::Nothing, |all| tell(Event::Now(all))));
        }
        Event::Now(now) => s.now = now,
        Event::Name(n) => s.name = n.chars().take(60).collect(),
        Event::Address(a) => s.address = a.chars().take(2000).collect(),
        Event::Next => return iced::widget::operation::focus(ADDRESS),
        Event::Add => {
            let (name, address) = (s.name.clone(), s.address.clone());
            return work(s, paths, None, move |p| webapps::add(p, &name, &address).map(drop));
        }
        Event::Row(id) => {
            s.failed = None;
            s.open = (s.open.as_ref() != Some(&id)).then_some(id);
        }
        Event::Start(id) => {
            // In its own process, which becomes Firefox.
            let start = move || {
                let child = std::process::Command::new("drg").args(["app", "open", &id]).spawn();
                match child {
                    Ok(mut c) => drop(c.wait()),
                    Err(e) => eprintln!("drg: {e}"),
                }
            };
            std::thread::spawn(start);
            return Task::done(Message::Close);
        }
        Event::Remove(app) => return work(s, paths, Some(app.id.clone()), move |p| webapps::remove(p, &app)),
        Event::Done(now, who, error) => {
            (s.busy, s.now) = (false, now);
            if error.is_none() && who.is_none() {
                (s.name, s.address) = (String::new(), String::new());
            }
            s.failed = error.map(|e| (who, e));
        }
    }
    Task::none()
}

pub fn view(i: &Shell) -> Piece<'_> {
    let (e, c, s) = (&i.e, &i.e.theme.colors, &i.set.webapps);
    let mut all = column![
        e.label(Opt::WebApps.name(), 16.0, c.text, true),
        note(i, t("They open with Firefox in a window of their own, without tabs or address bar, and show up among the applications. Each one keeps its own session."), false),
    ]
    .spacing(12);
    if !Path::new("/usr/bin/firefox").exists() {
        return all.push(note(i, t("Firefox is not installed. Tick it in the list above."), true)).into();
    }
    if !s.now.is_empty() {
        all = all.push(column(s.now.iter().map(|a| added(i, a))).spacing(2));
    }
    let name = entry(i, NAME, t("Name, such as Apple Music"), &s.name, false, |q| tell(Event::Name(q)), tell(Event::Next));
    let address = entry(i, ADDRESS, t("Address, such as music.apple.com"), &s.address, false, |q| tell(Event::Address(q)), tell(Event::Add));
    let button: Piece<'_> = if s.busy { e.label(t("One moment..."), 15.0, c.muted, false).into() } else { small_button(i, t("Add"), true, tell(Event::Add)) };
    all = all.push(name).push(row![container(address).width(Length::Fill), button].spacing(8).align_y(Center));
    all.push(said(i, None)).into()
}

fn added<'a>(i: &Shell, a: &WebApp) -> Piece<'a> {
    let (e, c, s) = (&i.e, &i.e.theme.colors, &i.set.webapps);
    let is_open = s.open.as_ref() == Some(&a.id);
    let address = a.address.trim_start_matches("https://").trim_end_matches('/').to_owned();
    let cells = row![icon(ico::GLOBE, 20.0, color(c.text)), container(e.label(a.name.clone(), 16.0, c.text, false)).width(Length::Fill).clip(true), container(e.label(address, 14.0, c.muted, false)).max_width(260).clip(true)];
    let cells = cells.spacing(14).align_y(Center).padding([0, 14]).height(46);
    let top = e.piece(CONTROL).fill(if is_open { color(c.raised) } else { Color::TRANSPARENT }).hover(color(c.raised)).on_press(tell(Event::Row(a.id.clone()))).around(cells);
    if !is_open {
        return top;
    }
    let buttons = row![small_button(i, t("Open"), true, tell(Event::Start(a.id.clone()))), small_button(i, t("Remove"), false, tell(Event::Remove(a.clone())))].spacing(8);
    let inner = column![note(i, t("Removing it also forgets its session."), false), buttons].push(said(i, Some(&a.id))).spacing(10);
    e.piece(CONTROL).fill(color(c.raised)).around(column![top, container(inner).padding(Padding { left: 48.0, right: 14.0, bottom: 14.0, top: 4.0 })])
}

fn said<'a>(i: &Shell, who: Option<&String>) -> Option<Piece<'a>> {
    i.set.webapps.failed.as_ref().filter(|(w, _)| w.as_ref() == who).map(|(_, text)| note(i, *text, true))
}

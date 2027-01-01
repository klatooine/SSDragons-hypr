//! Settings, Keys and mouse: the DPI and the polling rate of a Logitech Superlight.

use drg_core::{
    i18n::t,
    mouse::{self, Choice, Model, Problem, Seen},
    settings as prefs,
};
use iced::{
    Alignment::Center,
    Task,
    widget::{column, container, row},
};
use shell::feeds::job;

use super::{line, note, options, send};
use crate::{
    Message, Piece, Shell,
    panels::{rule, small_button},
};

/// The ones that people ask for the most. Between them, the arrows go in steps.
const USUAL: [u16; 4] = [400, 800, 1600, 3200];
const STEP: u16 = 50;

#[derive(Default)]
pub struct State {
    /// `None`: there is none, or it is not known yet.
    now: Option<Result<Seen, Problem>>,
    /// It is being written. What is chosen meanwhile waits for its turn.
    busy: bool,
    next: Option<Option<Choice>>,
    failed: Option<Problem>,
}

impl State {
    pub fn closed(&mut self) {
        self.failed = None;
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    Look,
    Seen(Option<Result<Seen, Problem>>),
    /// `None`: what the profile kept in the mouse says.
    Choose(Option<Choice>),
    Done(&'static Model, Option<Choice>, Result<(), Problem>),
}

fn tell(e: Event) -> Message {
    send(super::Event::Mouse(e))
}

pub fn look() -> Task<Message> {
    Task::perform(job(mouse::look), |s| s.map_or(Message::Nothing, |s| tell(Event::Seen(s))))
}

pub fn update(i: &mut Shell, e: Event) -> Task<Message> {
    let s = &mut i.set.mouse;
    match e {
        Event::Look => return look(),
        // While it is being written, what was read is old.
        Event::Seen(now) => {
            if !s.busy {
                s.now = now;
            }
        }
        Event::Choose(want) => {
            let Some(Ok(seen)) = &mut s.now else { return Task::none() };
            // It shows at once; if it cannot be, it goes back.
            if let Some(w) = want {
                (seen.now, seen.by_itself) = (w, false);
            }
            s.failed = None;
            if s.busy {
                s.next = Some(want);
                return Task::none();
            }
            s.busy = true;
            let model = seen.model;
            return Task::perform(job(move || mouse::put(model, want)), move |r| r.map_or(Message::Nothing, |r| tell(Event::Done(model, want, r))));
        }
        Event::Done(model, want, how) => {
            s.busy = false;
            match how {
                // What the mouse did not accept is not kept.
                Ok(()) => match prefs::set_mouse(&i.paths, model.id, want) {
                    Ok(p) => i.e.settings = p,
                    Err(e) => eprintln!("{e}"),
                },
                Err(e) => {
                    (s.failed, s.next) = (Some(e), None);
                    return look();
                }
            }
            return match i.set.mouse.next.take() {
                Some(next) => Task::done(tell(Event::Choose(next))),
                // Its own profile may say anything.
                None if want.is_none() => look(),
                None => Task::none(),
            };
        }
    }
    Task::none()
}

fn why(p: Problem) -> &'static str {
    match p {
        Problem::Away => t("The mouse does not answer. Move it, so that it wakes up, and try again."),
        Problem::NotAllowed => t("There is no permission to talk to the mouse. Update drg, in Updates, to have it."),
        Problem::Refused => t("The mouse did not accept it."),
    }
}

/// Nothing where there is no such mouse.
pub fn view<'a>(i: &Shell) -> Option<Piece<'a>> {
    let (e, c, s) = (&i.e, &i.e.theme.colors, &i.set.mouse);
    let seen = match s.now.as_ref()? {
        Ok(seen) => seen,
        Err(p) => return Some(column![rule(i), note(i, why(*p), true), small_button(i, t("Try again"), false, tell(Event::Look)), rule(i)].spacing(16).into()),
    };
    let now = seen.now;
    let choose = |dpi: u16, rate: u16| tell(Event::Choose(Some(Choice { dpi, rate })));
    let to = |dpi: u16| seen.dpis.nearest(dpi).unwrap_or(now.dpi);
    let arrow = |sign: &'static str, dpi: u16| e.button(container(e.label(sign, 20.0, c.text, true)).center_x(40).center_y(40), false, choose(to(dpi), now.rate));
    let dpi = row![arrow("‹", now.dpi.saturating_sub(STEP)), container(e.label(now.dpi.to_string(), 16.0, c.text, true)).center_x(90), arrow("›", now.dpi.saturating_add(STEP))].align_y(Center);
    let usual = USUAL.iter().filter(|d| to(**d) == **d).map(|d| (d.to_string(), *d == now.dpi, choose(*d, now.rate))).collect();
    let rates = seen.rates.iter().map(|r| (format!("{r} Hz"), *r == now.rate, choose(now.dpi, *r))).collect();
    let mut all = column![
        rule(i),
        e.label(format!("Logitech {}", seen.model.name), 17.0, c.text, true),
        line(i, t("Sensitivity (DPI)"), dpi),
        options(i, t("Common values"), usual),
        options(i, t("Polling rate"), rates),
    ]
    .spacing(16);
    if now.rate > 1000 {
        all = all.push(note(i, t("Above 1000 Hz the battery drains faster and games use more processor."), false));
    }
    all = all.push(if seen.by_itself {
        note(i, t("These values come from the profile stored in the mouse. Once you choose one here, drg applies yours each time the mouse wakes up."), false)
    } else {
        small_button(i, t("Use the profile stored in the mouse"), false, tell(Event::Choose(None)))
    });
    Some(all.push(s.failed.map(|p| note(i, why(p), true))).push(rule(i)).into())
}

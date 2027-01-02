//! Settings, Startup: the picture of the boot screen. It is seen here first, and waits for "Apply".

use std::{path::PathBuf, thread};

use drg_core::{
    apply::run_quiet,
    bootimage::{self, Failed, Ready},
    i18n::t,
    paths::Paths,
    wallpapers,
};
use iced::{
    Alignment::Center,
    Length, Task,
    widget::{column, container, image::Handle, row},
};
use shell::feeds::job;

use super::{at, card, missing, note, options::Opt, photos, send};
use crate::{
    Message, Piece, Shell,
    panels::{gap, rule, small_button},
};

const FOLDER: &[&str] = &["sh", "-c", "mkdir -p ~/Documents/wallpapers/startup && xdg-open ~/Documents/wallpapers/startup"];

/// `None`: the logo of drg.
type Chosen = Option<PathBuf>;

#[derive(Default)]
pub struct State {
    /// How the boot screen is, or how it will be.
    preview: Option<Handle>,
    /// Chosen and not applied yet, and ready once it has been read.
    wish: Option<(Chosen, Option<Option<Ready>>)>,
    /// The startup files are being made.
    busy: bool,
    /// What there is to say, and whether it is bad.
    said: Option<(&'static str, bool)>,
}

impl State {
    pub fn closed(&mut self) {
        // What is being done goes on without the panel.
        if !self.busy {
            (self.wish, self.said) = (None, None);
        }
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    Now(Handle),
    Choose(Chosen),
    /// Read, with how it will look. `None`: it could not be.
    Chosen(Chosen, Option<(Option<Ready>, Handle)>),
    Discard,
    Apply,
    Done(Result<(), Failed>),
}

fn tell(e: Event) -> Message {
    send(super::Event::Startup(e))
}

fn handle(p: image::RgbaImage) -> Handle {
    Handle::from_rgba(p.width(), p.height(), p.into_raw())
}

fn told<T>(r: drg_core::Res<T>) -> Option<T> {
    r.inspect_err(|e| eprintln!("{e}")).ok()
}

pub fn look(paths: &Paths) -> Task<Message> {
    let paths = paths.clone();
    Task::perform(job(move || told(bootimage::preview_current(&paths)).map(handle)), |h| h.flatten().map_or(Message::Nothing, |h| tell(Event::Now(h))))
}

pub fn update(s: &mut State, paths: &Paths, event: Event) -> Task<Message> {
    match event {
        Event::Now(h) => {
            if s.wish.is_none() {
                s.preview = Some(h);
            }
        }
        Event::Choose(which) => {
            if s.busy {
                return Task::none();
            }
            (s.wish, s.said) = (Some((which.clone(), None)), None);
            let paths = paths.clone();
            let read = move || {
                let made = told(which.as_deref().map(bootimage::prepare).transpose());
                let made = made.and_then(|r| told(bootimage::preview(&paths, r.as_ref())).map(|p| (r, handle(p))));
                (which, made)
            };
            return Task::perform(job(read), |r| r.map_or(Message::Nothing, |(which, made)| tell(Event::Chosen(which, made))));
        }
        Event::Chosen(which, made) => {
            // Another may have been chosen meanwhile.
            if let Some((_, ready)) = s.wish.as_mut().filter(|(w, _)| *w == which) {
                match made {
                    Some((r, h)) => (*ready, s.preview) = (Some(r), Some(h)),
                    None => {
                        (s.wish, s.said) = (None, Some((t("That picture could not be read."), true)));
                        return look(paths);
                    }
                }
            }
        }
        Event::Discard => {
            (s.wish, s.said) = (None, None);
            return look(paths);
        }
        Event::Apply => {
            let Some((_, Some(ready))) = s.wish.clone().filter(|_| !s.busy) else { return Task::none() };
            (s.busy, s.said) = (true, None);
            let work = Task::perform(job(move || bootimage::set(ready.as_ref())), |r| tell(Event::Done(r.unwrap_or(Err(Failed::Other)))));
            // This panel keeps the keyboard: the password could not be typed.
            return Task::done(Message::Close).chain(work);
        }
        Event::Done(how) => {
            s.busy = false;
            let (text, bad) = match how {
                Ok(()) => (t("The startup picture is ready. You will see it the next time the computer starts."), false),
                Err(Failed::NotAllowed) => (t("Nothing has changed: it needs the password of someone who can use sudo."), true),
                Err(Failed::NotInUse) => (t("Nothing has changed: the boot screen of SSDragons-hypr is not in use."), true),
                Err(Failed::NoRoom) => (t("Nothing has changed: there is no room left in the startup partition."), true),
                Err(Failed::Other) => (t("The startup files could not be made, so the picture there was before is back."), true),
            };
            s.said = Some((text, bad));
            // It takes long enough to be doing something else by now.
            thread::spawn(move || run_quiet("notify-send", &["--app-name", drg_core::NAME, t("Startup"), text]));
            // Without the password, what was chosen stays, to try again.
            if how != Err(Failed::NotAllowed) {
                s.wish = None;
                return look(paths);
            }
        }
    }
    Task::none()
}

pub fn view(i: &Shell) -> Piece<'_> {
    let (e, c, s) = (&i.e, &i.e.theme.colors, &i.set.startup);
    if !bootimage::is_installed() {
        return card(i, vec![at(i, Opt::BootPicture, missing(i, t("The boot screen is not set up"), t("Say yes to it in the installer to have it"), t("Open"), crate::INSTALLER))]);
    }
    let mut head = row![e.label(Opt::BootPicture.name(), 16.0, c.text, true), gap()].spacing(8).align_y(Center).height(42);
    if s.busy {
        head = head.push(e.label(t("Making the startup files..."), 15.0, c.muted, false));
    } else if let Some((_, ready)) = &s.wish {
        head = head.push(small_button(i, t("Discard"), false, tell(Event::Discard)));
        head = head.push(ready.is_some().then(|| small_button(i, t("Apply"), true, tell(Event::Apply))));
    }
    let seen: Option<Piece<'_>> = s.preview.as_ref().map(|h| container(iced::widget::image(h.clone()).width(400)).center_x(Length::Fill).into());
    let about = if s.busy || s.wish.is_some() {
        t("It asks for your password and takes about a minute. Do not turn the computer off until the notice says that it is ready.")
    } else {
        t("What the computer shows while it starts, and behind the password of an encrypted disk. If it ever could not be read, the dragon comes out.")
    };
    let chosen = s.wish.as_ref().map(|(w, _)| w);
    let logo = |name, which: Chosen| {
        let on = chosen == Some(&which);
        small_button(i, name, on, tell(Event::Choose(which)))
    };
    let green = i.paths.repo.join("art/logo-green.png");
    let mark = chosen.and_then(Option::as_ref);
    let grid = |files: &[wallpapers::Wallpaper]| photos(i, files, mark, |f| tell(Event::Choose(Some(f.path.clone()))));
    let own = bootimage::own(&i.paths);
    let mut all = column![head, s.said.map(|(text, bad)| note(i, text, bad)), seen, note(i, about, false), rule(i), row![logo(t("The dragon"), None), logo(t("The green dragon"), Some(green))].spacing(8)].spacing(16);
    all = all.push(rule(i)).push(row![e.label(t("Yours"), 16.0, c.text, true), gap(), small_button(i, t("Open the folder"), false, Message::Session(FOLDER))].align_y(Center));
    all = all.push(if own.is_empty() {
        note(i, t("Put your pictures in Documents/wallpapers/startup and they show up here. One without a background, such as a logo, goes in the place of the dragon."), false)
    } else {
        grid(&own)
    });
    all.push(rule(i)).push(e.label(t("The wallpapers of this theme"), 16.0, c.text, true)).push(grid(&wallpapers::of(&e.theme))).into()
}

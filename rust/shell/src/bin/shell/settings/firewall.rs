//! Settings, Firewall. What is touched waits for "Apply", so that the password is asked once.

use drg_core::i18n::{t, tf};
use iced::{
    Alignment::Center,
    Length, Task,
    widget::{column, container, row},
};
use shell::{
    feeds::job,
    firewall::{self, Failed, Firewall, State as Is},
};

use super::{Section, in_terminal, note, send, title};
use crate::{
    Message, Piece, Shell,
    panels::{entry, gap, on_off, rule, small_button},
};

#[derive(Default)]
pub struct State {
    /// `None`: not known yet.
    now: Option<Firewall>,
    /// As it will be.
    wish: Firewall,
    typed: String,
    udp: bool,
    /// What was typed is no port.
    wrong: bool,
    /// The password is being asked for.
    busy: bool,
    /// The panel is about to come back, with what there is to say.
    back: bool,
    /// What there is to say, and whether it is bad.
    said: Option<(&'static str, bool)>,
}

impl State {
    pub fn closed(&mut self) {
        (self.typed, self.wrong) = (String::new(), false);
        // The panel closes to let the password be seen: what was chosen has to be there after.
        if !self.busy && !std::mem::take(&mut self.back) {
            self.said = None;
            self.wish = self.now.clone().unwrap_or_default();
        }
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    Now(Firewall),
    OnOff,
    Ssh,
    Steam,
    Typed(String),
    Udp(bool),
    Add,
    Port(String),
    Rule(String),
    Discard,
    Apply,
    Done(Result<(), Failed>, Firewall),
}

fn tell(e: Event) -> Message {
    send(super::Event::Firewall(e))
}

pub fn look() -> Task<Message> {
    Task::perform(job(firewall::look), |f| f.map_or(Message::Nothing, |f| tell(Event::Now(f))))
}

pub fn update(s: &mut State, is_open: bool, event: Event) -> Task<Message> {
    match event {
        // What was already touched is not lost.
        Event::Now(now) => {
            if s.now.as_ref().is_none_or(|old| *old == s.wish) {
                s.wish = now.clone();
            }
            s.now = Some(now);
        }
        Event::OnOff => s.wish.state = if s.wish.state == Is::On { Is::Off } else { Is::On },
        Event::Ssh => s.wish.ssh = !s.wish.ssh,
        Event::Steam => s.wish.steam = !s.wish.steam,
        Event::Typed(q) => (s.typed, s.wrong) = (q.chars().take(11).collect(), false),
        Event::Udp(udp) => s.udp = udp,
        Event::Add => {
            let Some(p) = firewall::port(&s.typed) else {
                s.wrong = true;
                return Task::none();
            };
            let p = format!("{p}/{}", if s.udp { "udp" } else { "tcp" });
            if !s.wish.ports.contains(&p) {
                s.wish.ports.push(p);
            }
            s.typed.clear();
        }
        Event::Port(p) => s.wish.ports.retain(|x| *x != p),
        Event::Rule(r) => s.wish.others.retain(|x| *x != r),
        Event::Discard => (s.wish, s.said) = (s.now.clone().unwrap_or_default(), None),
        Event::Apply => {
            let steps = firewall::steps(s.now.as_ref().unwrap_or(&s.wish), &s.wish);
            if s.busy || steps.is_empty() {
                return Task::none();
            }
            (s.busy, s.said) = (true, None);
            let work = move || (firewall::change(&steps), firewall::look());
            let work = Task::perform(job(work), |r| {
                let (how, now) = r.unwrap_or_else(|| (Err(Failed::Other), Firewall::default()));
                tell(Event::Done(how, now))
            });
            // This panel is over the windows and keeps the keyboard: the password could not be typed.
            return Task::done(Message::Close).chain(work);
        }
        Event::Done(how, now) => {
            s.busy = false;
            s.said = Some(match how {
                Ok(()) => (t("Done."), false),
                Err(Failed::Restart) => (t("The firewall starts when you restart the computer."), false),
                Err(Failed::NotAllowed) => (t("Nothing has changed: it needs the password of someone who can use sudo."), true),
                Err(Failed::Other) => (t("It could not be done. This is how it is now."), true),
            });
            // Without the password, what was chosen stays, to try again.
            if how != Err(Failed::NotAllowed) {
                s.wish = now.clone();
            }
            s.now = Some(now);
            if !is_open {
                s.back = true;
                return Task::done(Message::Settings(Section::Firewall));
            }
        }
    }
    Task::none()
}

pub fn view(i: &Shell) -> Piece<'_> {
    let (e, c, s) = (&i.e, &i.e.theme.colors, &i.set.firewall);
    let name = title(i, t("Firewall"));
    let Some(now) = &s.now else { return column![name, note(i, t("Looking..."), false)].spacing(16).into() };
    match &now.state {
        Is::Missing => {
            return column![name, in_terminal(i, t("The firewall is not set up"), t("Tick it in the list to have it"), t("Choose"), crate::APPS)].spacing(16).into();
        }
        Is::Other(who) => return column![name, note(i, tf("This computer already has another firewall, {}, and it is changed with its own program.", &[who]), false)].spacing(16).into(),
        Is::Unknown => return column![name, note(i, t("The firewall could not be looked at."), true)].spacing(16).into(),
        Is::On | Is::Off => {}
    }
    let w = &s.wish;
    let mut head = row![name, gap()].spacing(8).align_y(Center).height(42);
    if s.busy {
        head = head.push(e.label(t("Waiting for your password..."), 15.0, c.muted, false));
    } else if w != now {
        head = head.push(small_button(i, t("Discard"), false, tell(Event::Discard))).push(small_button(i, t("Apply"), true, tell(Event::Apply)));
    }
    let words = |name: &'static str, about: &'static str| column![e.label(name, 16.0, c.text, false), e.label(about, 15.0, c.muted, false)].spacing(2).width(Length::Fill);
    let switch = |name, about, on, event| row![words(name, about), on_off(i, on, tell(event))].spacing(12).align_y(Center);
    // One that can be taken away.
    let open = |name: String, event| {
        row![container(e.label(name, 16.0, c.text, false).wrapping(iced::widget::text::Wrapping::WordOrGlyph)).width(Length::Fill), small_button(i, t("Remove"), false, tell(event))].spacing(12).align_y(Center).into()
    };
    let mut all = column![
        head,
        s.said.map(|(text, bad)| note(i, text, bad)),
        switch(t("Firewall"), t("On, nothing comes in from the network that was not asked for"), w.state == Is::On, Event::OnOff),
        rule(i),
        e.label(t("Let in"), 16.0, c.muted, false),
        switch(t("SSH"), t("A terminal here from another computer, from any network"), w.ssh, Event::Ssh),
        switch(t("Steam at home"), t("Remote Play and copying games between computers"), w.steam, Event::Steam),
    ]
    .spacing(16);
    let protocol = |name, udp| small_button(i, name, s.udp == udp, tell(Event::Udp(udp)));
    let field = entry(i, "port", t("Port, such as 8080 or 8000-8010"), &s.typed, false, |q| tell(Event::Typed(q)), tell(Event::Add));
    all = all
        .push(rule(i))
        .push(words(t("Other ports"), t("For the computers of your local network")))
        .push((!w.ports.is_empty()).then(|| column(w.ports.iter().map(|p| open(p.replace(':', "-").replace('/', " ").to_uppercase(), Event::Port(p.clone())))).spacing(6)))
        .push(row![container(field).width(Length::Fill), protocol("TCP", false), protocol("UDP", true), small_button(i, t("Add"), false, tell(Event::Add))].spacing(8).align_y(Center))
        .push(s.wrong.then(|| note(i, t("Write a port, such as 8080, or several in a row, such as 8000-8010."), true)));
    if !w.others.is_empty() {
        let rows = w.others.iter().map(|r| open(r.trim_start_matches("ufw ").to_owned(), Event::Rule(r.clone())));
        all = all.push(rule(i)).push(words(t("Rules given by hand"), t("With the ufw command"))).push(column(rows).spacing(6));
    }
    all.push(rule(i)).push(note(i, t("NetBird, Docker, printers and network folders already get through. The ports that a container of Docker publishes do not go through the firewall."), false)).into()
}

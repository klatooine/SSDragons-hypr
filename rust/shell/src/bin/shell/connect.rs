//! Wi-Fi, Bluetooth and NetBird.

use drg_core::i18n::{self, t, tf};
use iced::{
    Alignment::Center,
    Color, Length, Task,
    widget::{column, container, row},
};
use shell::{
    bluetooth::{self, Bluetooth, Question},
    feeds::job,
    icons::{self as ico, icon},
    look::{CONTROL, color},
    netbird::{self, Netbird, State},
    wifi::{self, Link, Net, Security, Wifi},
};

use crate::{
    Message, Piece, Shell,
    panels::{entry, gap, list, on_off, rule, small_button},
};

/// What the three panels know and what the person is doing in them.
#[derive(Default)]
pub struct Links {
    wifi: Option<Wifi>,
    bluetooth: Option<Bluetooth>,
    netbird: Option<Netbird>,
    /// The row that is open: a network or a device.
    chosen: Option<String>,
    password: String,
    hidden_name: String,
    /// What it is working on.
    busy: Option<String>,
    /// What went wrong, and in which row.
    failed: Option<(String, String)>,
    question: Option<Question>,
}

#[derive(Debug, Clone)]
pub enum Event {
    Wifi(Wifi),
    Bluetooth(bluetooth::Update),
    Netbird(Netbird),
    /// Opens a row, or closes it.
    Choose(String),
    Password(String),
    HiddenName(String),
    TurnWifi(bool),
    Join(Net),
    LeaveWifi,
    ForgetNet(Net),
    TurnBluetooth(bool),
    Pair(bluetooth::Device),
    Unlink(bluetooth::Device),
    ForgetDevice(bluetooth::Device),
    Answer(bool),
    TurnNetbird(bool),
    /// Which row, and what went wrong.
    Done(String, Option<String>),
}

const HIDDEN: &str = "\0hidden";
const RADIO: &str = "\0radio";

fn work(l: &mut Links, who: String, job_of: impl FnOnce() -> Option<String> + Send + 'static) -> Task<Message> {
    (l.busy, l.failed) = (Some(who.clone()), None);
    Task::perform(job(job_of), move |r| Message::Link(Event::Done(who.clone(), r.flatten())))
}

/// The reason, in a few words.
fn reason<T>(r: zbus::Result<T>) -> Option<String> {
    let e = r.err()?;
    Some(match &e {
        zbus::Error::MethodError(name, text, _) => match name.rsplit('.').next().unwrap_or_default() {
            "AuthenticationFailed" | "AuthenticationRejected" | "AuthenticationCanceled" | "AuthenticationTimeout" => t("It did not accept the pairing.").into(),
            "ConnectionAttemptFailed" => t("It does not answer. Is it on and near?").into(),
            _ => text.as_deref().and_then(|t| t.lines().next()).unwrap_or(name.as_str()).chars().take(160).collect(),
        },
        _ => e.to_string(),
    })
}

pub fn update(l: &mut Links, event: Event) -> Task<Message> {
    match event {
        Event::Wifi(w) => l.wifi = Some(w),
        Event::Bluetooth(bluetooth::Update::Now(b)) => l.bluetooth = Some(b),
        Event::Bluetooth(bluetooth::Update::Asks(q)) => l.question = q,
        Event::Netbird(n) => l.netbird = Some(n),
        Event::Choose(who) => {
            let same = l.chosen.as_ref() == Some(&who);
            l.password.clear();
            l.failed = None;
            l.chosen = (!same).then_some(who);
            return iced::widget::operation::focus(if l.chosen.as_deref() == Some(HIDDEN) { "hidden" } else { "password" });
        }
        Event::Password(p) => l.password = p.chars().take(64).collect(),
        Event::HiddenName(n) => l.hidden_name = n.chars().take(32).collect(),
        Event::TurnWifi(on) => {
            if let Some(w) = &mut l.wifi {
                w.on = on;
            }
            return work(l, RADIO.into(), move || reason(wifi::turn(on)));
        }
        Event::Join(n) => {
            // It is always at least 8, so there is no need to try.
            if n.needs_password() && l.password.len() < 8 {
                l.failed = Some((row_of(&n), t("The password has 8 characters or more.").into()));
                return Task::none();
            }
            let password = std::mem::take(&mut l.password);
            return work(l, row_of(&n), move || match wifi::connect(&n, &password) {
                Ok(true) => None,
                Ok(false) if n.needs_password() => Some(t("Could not connect. Check the password.").into()),
                Ok(false) if n.is_saved() => Some(t("Could not connect. If the password changed, forget it and connect again.").into()),
                Ok(false) => Some(t("Could not connect.").into()),
                e => reason(e),
            });
        }
        Event::LeaveWifi => return work(l, RADIO.into(), || reason(wifi::disconnect())),
        Event::ForgetNet(n) => return work(l, row_of(&n), move || reason(wifi::forget(&n))),
        Event::TurnBluetooth(on) => {
            if let Some(b) = &mut l.bluetooth {
                b.on = on;
            }
            return work(l, RADIO.into(), move || reason(bluetooth::turn(on)));
        }
        Event::Pair(d) => return work(l, d.id().to_owned(), move || reason(bluetooth::connect(&d))),
        Event::Unlink(d) => return work(l, d.id().to_owned(), move || reason(bluetooth::disconnect(&d))),
        Event::ForgetDevice(d) => return work(l, d.id().to_owned(), move || reason(bluetooth::forget(&d))),
        Event::Answer(yes) => {
            if let Some(q) = l.question.take() {
                q.answer(yes);
            }
        }
        Event::TurnNetbird(on) => return work(l, RADIO.into(), move || netbird::turn(on).err()),
        Event::Done(who, error) => {
            if l.busy.as_ref() == Some(&who) {
                l.busy = None;
            }
            l.question = None;
            match error {
                Some(e) => l.failed = Some((who, e)),
                None if l.chosen.as_ref() == Some(&who) => l.chosen = None,
                None => {}
            }
        }
    }
    Task::none()
}

/// The panel was closed: nothing typed is kept.
pub fn closed(l: &mut Links) {
    if let Some(q) = l.question.take() {
        q.answer(false);
    }
    *l = Links { busy: l.busy.take(), ..Links::default() };
}

fn row_of(n: &Net) -> String {
    if n.strength == 0 && !n.away { HIDDEN.to_owned() } else { n.name.clone() }
}

fn head<'a>(i: &Shell, name: &'static str, on: Option<bool>, turn: fn(bool) -> Event) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    row![e.label(name, 21.0, c.text, true), gap()].push(on.map(|on| on_off(i, on, Message::Link(turn(!on))))).align_y(Center).height(40).into()
}

fn note<'a>(i: &Shell, text: impl Into<String>, alert: bool) -> Piece<'a> {
    let c = &i.e.theme.colors;
    i.e.label(text.into(), 15.0, if alert { c.alert } else { c.muted }, false).wrapping(iced::widget::text::Wrapping::WordOrGlyph).width(Length::Fill).into()
}

/// What went wrong in that row.
fn trouble<'a>(i: &Shell, who: &str) -> Option<Piece<'a>> {
    i.links.failed.as_ref().filter(|(w, _)| w == who).map(|(_, text)| note(i, text.clone(), true))
}

struct Row {
    who: String,
    drawing: &'static [u8],
    name: String,
    about: String,
    active: bool,
    locked: bool,
}

/// A row that opens with a click to show what can be done with it.
fn line<'a>(i: &Shell, r: Row, more: Option<Piece<'a>>) -> Piece<'a> {
    let Row { who, drawing, name, about, active, locked } = r;
    let (e, c) = (&i.e, &i.e.theme.colors);
    let col = if active { c.accent } else { c.text };
    let mut cells = row![icon(drawing, 20.0, color(col)), container(e.label(name, 16.0, col, active)).width(Length::Fill).clip(true)].spacing(14).align_y(Center);
    if !about.is_empty() {
        cells = cells.push(e.label(about, 14.0, c.muted, false));
    }
    if locked {
        cells = cells.push(icon(ico::LOCKED, 15.0, color(c.muted)));
    }
    let open = more.is_some();
    let top = e.piece(CONTROL).fill(if open { color(c.raised) } else { Color::TRANSPARENT }).hover(color(c.raised)).on_press(Message::Link(Event::Choose(who))).around(cells.padding([0, 14]).height(44));
    let Some(more) = more else { return top };
    e.piece(CONTROL).fill(color(c.raised)).around(column![top, container(more).padding(iced::Padding { left: 14.0, right: 14.0, bottom: 14.0, top: 4.0 })])
}

pub fn wifi(i: &Shell) -> Piece<'_> {
    let l = &i.links;
    let Some(w) = &l.wifi else { return container(head(i, t("Wi-Fi"), None, Event::TurnWifi)).padding(22).into() };
    let mut all = column![head(i, t("Wi-Fi"), w.there.then_some(w.on), Event::TurnWifi)].spacing(14).padding(22);
    all = all.push(trouble(i, RADIO));
    if !w.there {
        return all.push(note(i, t("There is no Wi-Fi card."), false)).into();
    }
    if !w.on {
        return all.push(note(i, t("Wi-Fi is off."), false)).into();
    }
    if w.nets.iter().all(|n| n.away) {
        all = all.push(note(i, t("Looking for networks..."), false));
    }
    let (around, away): (Vec<&Net>, Vec<&Net>) = w.nets.iter().partition(|n| !n.away);
    let mut rows = column![].spacing(2);
    for n in around {
        rows = rows.push(net(i, n));
    }
    rows = rows.push(hidden(i));
    if !away.is_empty() {
        rows = rows.push(container(i.e.label(t("Saved, out of reach"), 15.0, i.e.theme.colors.muted, false)).padding([10, 14]));
        for n in away {
            rows = rows.push(net(i, n));
        }
    }
    all.push(list(i, rows, 560.0)).into()
}

fn net<'a>(i: &'a Shell, n: &'a Net) -> Piece<'a> {
    let l = &i.links;
    let who = n.name.clone();
    let busy = l.busy.as_ref() == Some(&who) || n.joining;
    let about = match n {
        _ if busy => t("Connecting..."),
        n if n.in_use => t("Connected"),
        n if n.is_saved() && !n.away => t("Saved"),
        _ => "",
    };
    let drawing = if n.strength >= 60 || n.away { ico::WIFI } else if n.strength >= 35 { ico::WIFI_FAIR } else { ico::WIFI_POOR };
    let locked = !matches!(n.security, Security::Open) && !n.away;
    // That of the network in use is always open.
    let link = l.wifi.as_ref().and_then(|w| w.link.as_ref()).filter(|_| n.in_use);
    let more = (link.is_some() || l.chosen.as_ref() == Some(&who)).then(|| {
        let mut inner = column![].push(link.map(|k| details(i, k))).spacing(10);
        if n.security == Security::Other && !n.is_saved() {
            inner = inner.push(note(i, t("It asks for more than a password. Set it up once in a terminal with nmtui."), false));
        } else if n.needs_password() {
            inner = inner.push(entry(i, "password", t("Password"), &l.password, true, |p| Message::Link(Event::Password(p)), Message::Link(Event::Join(n.clone()))));
        }
        if n.security == Security::Open {
            inner = inner.push(note(i, t("It has no password: others nearby can see part of what you do."), false));
        }
        inner = inner.push(trouble(i, &who));
        let mut buttons = row![gap()].spacing(8);
        if n.is_saved() {
            buttons = buttons.push(small_button(i, t("Forget"), false, Message::Link(Event::ForgetNet(n.clone()))));
        }
        if n.in_use {
            buttons = buttons.push(small_button(i, t("Disconnect"), false, Message::Link(Event::LeaveWifi)));
        } else if !n.away && !busy && (n.is_saved() || n.security != Security::Other) {
            buttons = buttons.push(small_button(i, t("Connect"), true, Message::Link(Event::Join(n.clone()))));
        }
        inner.push(buttons).into()
    });
    line(i, Row { who, drawing, name: n.name.clone(), about: about.to_owned(), active: n.in_use, locked }, more)
}

/// About the connection in use. What is not known is left out.
fn details<'a>(i: &Shell, k: &Link) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let band = k.band().map(|(band, channel)| {
        let band = if i18n::decimal_comma() { band.replace('.', ",") } else { band.to_owned() };
        tf("{} GHz, channel {}", &[&band, &channel])
    });
    let speed = (k.speed > 0).then(|| format!("{} Mb/s", (k.speed + 500) / 1000));
    let some = |s: &str| (!s.is_empty()).then(|| s.to_owned());
    let protection = some(&k.protection).unwrap_or_else(|| t("None").to_owned());
    let all = [
        (t("Signal"), Some(format!("{}%", k.strength))),
        (t("Band"), band),
        (t("Speed"), speed),
        (t("Security"), Some(protection)),
        (t("Address of this computer"), some(&k.address)),
        ("IPv6", some(&k.address6)),
        (t("Router"), some(&k.router)),
        ("DNS", some(&k.dns.join(", "))),
        (t("Antenna"), some(&k.antenna)),
        (t("Card (MAC)"), some(&k.card)),
    ];
    let rows = all.into_iter().filter_map(|(name, value)| {
        let value = container(e.label(value?, 15.0, c.text, false).wrapping(iced::widget::text::Wrapping::WordOrGlyph).align_x(iced::alignment::Horizontal::Right)).width(Length::Fill).align_x(iced::alignment::Horizontal::Right);
        Some(row![e.label(name, 15.0, c.muted, false), value].spacing(16).into())
    });
    column(rows).spacing(6).into()
}

/// For networks that do not announce themselves.
fn hidden(i: &Shell) -> Piece<'_> {
    let l = &i.links;
    let more = (l.chosen.as_deref() == Some(HIDDEN)).then(|| {
        let join = Message::Link(Event::Join(Net::hidden(&l.hidden_name, l.password.is_empty())));
        let mut inner = column![
            entry(i, "hidden", t("Name of the network"), &l.hidden_name, false, |p| Message::Link(Event::HiddenName(p)), join.clone()),
            entry(i, "password", t("Password, if it has one"), &l.password, true, |p| Message::Link(Event::Password(p)), join.clone()),
        ]
        .spacing(10);
        inner = inner.push(trouble(i, HIDDEN));
        if l.busy.as_deref() == Some(HIDDEN) {
            inner = inner.push(note(i, t("Connecting..."), false));
        } else if !l.hidden_name.is_empty() {
            inner = inner.push(row![gap(), small_button(i, t("Connect"), true, join)]);
        }
        inner.into()
    });
    line(i, Row { who: HIDDEN.into(), drawing: ico::WIFI, name: t("Hidden network...").into(), about: String::new(), active: false, locked: false }, more)
}

pub fn bluetooth(i: &Shell) -> Piece<'_> {
    let (e, c, l) = (&i.e, &i.e.theme.colors, &i.links);
    let Some(b) = &l.bluetooth else { return container(head(i, t("Bluetooth"), None, Event::TurnBluetooth)).padding(22).into() };
    let mut all = column![head(i, t("Bluetooth"), b.there.then_some(b.on), Event::TurnBluetooth)].spacing(14).padding(22);
    all = all.push(trouble(i, RADIO));
    if !b.there {
        return all.push(note(i, t("There is no Bluetooth."), false)).into();
    }
    if !b.on {
        return all.push(note(i, t("Bluetooth is off."), false)).into();
    }
    if let Some(q) = &l.question {
        let name = b.devices.iter().find(|d| d.id() == q.device).map_or_else(|| t("A device").to_owned(), |d| d.name.clone());
        let mut inner = column![e.label(name, 17.0, c.text, true)].spacing(10);
        inner = inner.push(note(i, match (q.wants_answer(), &q.code) {
            (true, Some(_)) => t("Does it show this same code?"),
            (true, None) => t("It wants to pair with this computer."),
            _ => t("Type this code on it, and Enter."),
        }, false));
        inner = inner.push(q.code.as_ref().map(|code| container(e.label(code.clone(), 34.0, c.accent, true)).center_x(Length::Fill)));
        if q.wants_answer() {
            inner = inner.push(row![gap(), small_button(i, t("No"), false, Message::Link(Event::Answer(false))), small_button(i, t("Yes, pair"), true, Message::Link(Event::Answer(true)))].spacing(8));
        }
        all = all.push(e.piece(CONTROL).fill(color(c.raised)).around(container(inner).padding(16)));
    }
    let (mine, new): (Vec<_>, Vec<_>) = b.devices.iter().partition(|d| d.paired);
    let mut rows = column![].spacing(2);
    for d in mine {
        rows = rows.push(device(i, d));
    }
    rows = rows.push(container(note(i, if new.is_empty() { t("Looking for devices... Put yours in pairing mode.") } else { t("Around") }, false)).padding([10, 14]));
    for d in new {
        rows = rows.push(device(i, d));
    }
    all.push(list(i, rows, 560.0)).into()
}

fn device<'a>(i: &Shell, d: &bluetooth::Device) -> Piece<'a> {
    let l = &i.links;
    let who = d.id().to_owned();
    let busy = l.busy.as_ref() == Some(&who);
    let about = match (busy, d.connected, d.battery) {
        (true, ..) => t("One moment...").to_owned(),
        (_, true, Some(b)) => format!("{} · {b}%", t("Connected")),
        (_, true, None) => t("Connected").to_owned(),
        _ => String::new(),
    };
    let drawing = match d.kind.as_str() {
        k if k.starts_with("audio") => ico::HEADPHONES,
        "input-keyboard" => ico::KEYBOARD,
        "input-gaming" => ico::GAMEPAD,
        "phone" => ico::PHONE,
        "input-mouse" => ico::MOUSE,
        _ => ico::BLUETOOTH,
    };
    let more = (l.chosen.as_ref() == Some(&who)).then(|| {
        let mut buttons = row![gap()].spacing(8);
        if d.paired {
            buttons = buttons.push(small_button(i, t("Forget"), false, Message::Link(Event::ForgetDevice(d.clone()))));
        }
        if d.connected {
            buttons = buttons.push(small_button(i, t("Disconnect"), false, Message::Link(Event::Unlink(d.clone()))));
        } else if !busy {
            buttons = buttons.push(small_button(i, if d.paired { t("Connect") } else { t("Pair") }, true, Message::Link(Event::Pair(d.clone()))));
        }
        column![].push(trouble(i, &who)).push(buttons).spacing(10).into()
    });
    line(i, Row { who, drawing, name: d.name.clone(), about, active: d.connected, locked: false }, more)
}

pub fn netbird(i: &Shell) -> Piece<'_> {
    let (e, c, l) = (&i.e, &i.e.theme.colors, &i.links);
    let Some(n) = &l.netbird else { return container(head(i, "NetBird", None, Event::TurnNetbird)).padding(22).into() };
    let busy = l.busy.as_deref() == Some(RADIO);
    let switch = (n.state != State::NoService && !busy).then_some(n.state == State::On);
    let mut all = column![head(i, "NetBird", switch, Event::TurnNetbird)].spacing(14).padding(22);
    all = all.push(trouble(i, RADIO));
    let text = match n.state {
        State::NoService => t("Its service is not running.").to_owned(),
        State::NeedsLogin if busy => t("Log in with the page that has opened in the browser.").to_owned(),
        State::NeedsLogin => t("Turn it on to log in. It opens the browser.").to_owned(),
        State::Connecting => t("Connecting...").to_owned(),
        State::Off if busy => t("Connecting...").to_owned(),
        State::Off => t("Disconnected").to_owned(),
        State::On => tf("Connected as {}", &[&n.ip]),
    };
    all = all.push(note(i, text, false));
    if n.state == State::On && !n.peers.is_empty() {
        let rows = n.peers.iter().map(|p| {
            let col = if p.connected { c.text } else { c.muted };
            let dot = icon(ico::DOT, 16.0, color(if p.connected { c.accent } else { c.line }));
            row![dot, container(e.label(p.name.clone(), 15.0, col, p.connected)).width(Length::Fill).clip(true), e.label(p.ip.clone(), 14.0, c.muted, false)].spacing(12).align_y(Center).height(34).into()
        });
        all = all.push(rule(i)).push(list(i, column(rows), 460.0));
    }
    all.into()
}

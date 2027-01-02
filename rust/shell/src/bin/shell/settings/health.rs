//! Settings, Computer health: the disks, the room left in them and the firmware there is.

use drg_core::{
    details::Space,
    i18n::{t, tf},
};
use iced::{
    Alignment::Center,
    Length, Task,
    widget::{column, container, row},
};
use shell::{
    feeds::job,
    health::{self, Disk, Health, Room, State as Is},
    icons::{self as ico, icon},
    look::color,
};

use super::{card, inset, missing, note, options::Opt, send, told, when, whole};
use crate::{
    Message, Piece, Shell,
    gauges::gb,
    panels::{gap, small_button},
};

#[derive(Default)]
pub struct State {
    busy: bool,
    failed: Option<String>,
}

impl State {
    pub fn closed(&mut self) {
        self.failed = None;
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    Check,
    Checked(Option<String>),
}

fn tell(e: Event) -> Message {
    send(super::Event::Health(e))
}

/// The room changes all the time; what is in view is that of now.
pub fn look() -> Task<Message> {
    Task::perform(job(drg_core::details::spaces), |s| s.map_or(Message::Nothing, |s| Message::Health(health::Update::Spaces(s))))
}

pub fn update(s: &mut State, e: Event) -> Task<Message> {
    match e {
        Event::Check if s.busy => {}
        Event::Check => {
            (s.busy, s.failed) = (true, None);
            return Task::perform(job(|| told(health::check(), t("The health of the computer could not be looked at.")).err()), |r| tell(Event::Checked(r.flatten())));
        }
        Event::Checked(error) => {
            (s.busy, s.failed) = (false, error);
            return look();
        }
    }
    Task::none()
}

/// By its model, which is how whoever has to change it will look for it.
pub fn name(d: &Disk) -> String {
    if d.model.is_empty() { d.name.clone() } else { d.model.clone() }
}

pub fn place(s: &Space) -> String {
    if s.place == "/" { t("System").to_owned() } else { s.place.clone() }
}

pub fn free(s: &Space) -> String {
    tf("{} GB free of {} GB", &[&gb(s.free), &gb(s.total)])
}

/// What is wrong with a disk, and what to do about it.
pub fn trouble(d: &Disk) -> Option<String> {
    Some(match d.state {
        Is::Asleep | Is::Unknown | Is::Ok => return None,
        Is::Failing => t("The disk says that it is about to break. Copy your files to another one today, and change it.").to_owned(),
        Is::Errors => tf("It has damaged parts or has lost data: {} errors. Keep a copy of your files and think about changing it, above all if the number grows.", &[&d.errors]),
        Is::Worn => t("It has written all that its maker promised. It can last longer, but keep a copy of your files.").to_owned(),
    })
}

/// The same for a notice, where little fits.
pub fn in_short(d: &Disk) -> &'static str {
    match d.state {
        Is::Failing => t("Copy your files to another one today."),
        _ => t("Keep a copy of your files."),
    }
}

pub fn no_room(r: Room) -> &'static str {
    match r {
        Room::Low => t("Delete what you do not need, or empty the trash."),
        Room::Out => t("Programs and updates may fail. Make room as soon as you can."),
    }
}

fn disk<'a>(i: &Shell, d: &Disk) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let state = match d.state {
        Is::Asleep => t("It was asleep"),
        Is::Unknown => t("It does not say"),
        Is::Ok => t("Good"),
        Is::Worn => t("Worn out"),
        Is::Errors => t("With errors"),
        Is::Failing => t("About to break"),
    };
    let hours = d.hours.map(|h| tf("{} hours on", &[&h]));
    let worn = d.worn.map(|w| tf("{}% of its life used", &[&w]));
    let about: Vec<String> = [(!d.model.is_empty()).then(|| d.name.clone()), hours, worn].into_iter().flatten().collect();
    let bad = d.state > Is::Ok;
    let words = column![e.label(name(d), 16.0, c.text, false), e.label(about.join(" · "), 14.0, c.muted, false)].spacing(2);
    let head = row![icon(ico::DISK, 20.0, color(if bad { c.alert } else { c.text })), container(words).width(Length::Fill).clip(true), e.label(state, 15.0, if bad { c.alert } else { c.muted }, bad)].spacing(14).align_y(Center);
    column![head, trouble(d).map(|w| note(i, w, true))].spacing(8).into()
}

fn space<'a>(i: &Shell, s: &Space) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let low = health::room(s);
    let head = row![container(e.label(place(s), 15.0, c.text, false)).width(Length::Fill).clip(true), e.label(free(s), 15.0, if low.is_some() { c.alert } else { c.muted }, low.is_some())].spacing(12);
    let used = s.total.saturating_sub(s.free) as f32 / s.total.max(1) as f32;
    column![head, e.meter(used, false, 10.0), low.map(|r| note(i, no_room(r), true))].spacing(8).into()
}

fn firmware<'a>(i: &Shell, h: &Health) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let mut all = column![].spacing(12);
    match h.firmware.as_deref() {
        None => all = all.push(note(i, t("It has not looked yet."), false)),
        Some([]) => all = all.push(note(i, t("There is nothing new for this computer or for what is plugged into it."), false)),
        Some(list) => {
            all = all.push(column(list.iter().map(|f| {
                let name = row![e.label(f.name.clone(), 15.0, c.text, true), e.label(if f.urgent { t("important") } else { "" }, 14.0, c.alert, false)].spacing(10).align_y(Center);
                let versions = container(e.label(format!("{} → {}", f.old, f.new), 14.0, c.muted, false)).max_width(300).clip(true);
                row![container(name).width(Length::Fill).clip(true), versions].spacing(10).align_y(Center).height(30).into()
            })));
            all = all.push(missing(i, t("Update the firmware"), t("Opens a terminal that asks before each one"), t("Update"), crate::FIRMWARE));
            all = all.push(note(i, t("Plug in the charger, and do not turn the computer off until it ends."), false));
        }
    }
    if h.firmware_failed {
        all = all.push(note(i, t("The last time it could not look for firmware. It will try again tomorrow."), true));
    }
    all.push(note(i, t("It comes from fwupd.org, where the makers publish it. Not all of them do: Apple does not."), false)).into()
}

pub fn view(i: &Shell) -> Piece<'_> {
    let (e, c, s, h) = (&i.e, &i.e.theme.colors, &i.set.health, &i.health);
    let bad = h.disks.iter().any(|d| d.state > Is::Ok) || i.spaces.iter().any(|s| health::room(s).is_some());
    let state = match (bad, h.checked) {
        (true, _) => t("Something needs your attention."),
        (_, 0) => t("It has not looked yet."),
        _ => t("Everything looks fine."),
    };
    let mut words = column![e.label(state, 17.0, if bad { c.alert } else { c.text }, true)].spacing(4);
    if h.checked > 0 {
        words = words.push(e.label(tf("Checked {}", &[&when(i, h.checked)]), 15.0, c.muted, false));
    }
    let button: Piece<'_> = if s.busy { e.label(t("Looking..."), 16.0, c.muted, false).into() } else { small_button(i, t("Check now"), false, tell(Event::Check)) };
    let mut all = column![row![words, gap(), button].spacing(8).align_y(Center), s.failed.as_ref().map(|f| note(i, f.clone(), true))].spacing(16);
    if !h.disks.is_empty() {
        all = all.push(whole(i, Opt::Disks, card(i, h.disks.iter().map(|d| inset(disk(i, d))).collect())));
    }
    all.push(head(i, Opt::Space)).push(whole(i, Opt::Space, card(i, i.spaces.iter().map(|s| inset(space(i, s))).collect()))).push(head(i, Opt::Firmware)).push(whole(i, Opt::Firmware, card(i, vec![inset(firmware(i, h))]))).into()
}

fn head<'a>(i: &Shell, o: Opt) -> Piece<'a> {
    i.e.label(o.name(), 16.0, i.e.theme.colors.text, true).into()
}

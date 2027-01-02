//! Settings, Headset: what it has inside, and what drg does with it.

use drg_core::{
    headset::{Config, State as Known},
    i18n::{t, tf},
};
use iced::{
    Alignment::Center,
    Length, Task,
    widget::{column, container, row},
};
use shell::{
    feeds::job,
    headset::{self, Now},
    icons::{self as ico, icon},
    look::{CONTROL, color},
};

use super::{Opt, at, card, choices, inset, note, send, told_switch};
use crate::{
    Message, Piece, Shell,
    panels::{entry, small_button},
};

/// Of hearing one's own voice, from 0 to 128: in the middle of each of the four steps that the
/// Nova 7 has.
const VOICE: [u8; 4] = [0, 48, 80, 128];
const IDLE: [u32; 6] = [0, 10, 15, 30, 60, 90];
const SSCT: &[&str] = &["systemctl", "--user", "disable", "--now", "ssct.service"];

#[derive(Default)]
pub struct State {
    /// `None`: not read yet, or it cannot be.
    config: Option<Config>,
    /// ssct is doing it on its own.
    ssct: bool,
    /// The names of the programs, while they are being typed.
    typed: Option<String>,
}

impl State {
    pub fn closed(&mut self) {
        self.typed = None;
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    Looked(Option<Config>, bool),
    /// By its place in the file of ssct.
    Flag(Flag),
    Voice(u8),
    Idle(u32),
    Preset(u8),
    Typed(String),
    Enter,
    /// drg takes over from ssct.
    TakeOver,
}

#[derive(Debug, Clone, Copy)]
pub enum Flag {
    Switch,
    Back,
    Mix,
    Invert,
}

fn tell(e: Event) -> Message {
    send(super::Event::Headset(e))
}

pub fn look(i: &Shell) -> Task<Message> {
    let paths = i.paths.clone();
    let look = move || (Config::load(&paths).inspect_err(|e| eprintln!("{e}")).ok(), headset::is_ssct_running());
    Task::perform(job(look), |r| r.map_or(Message::Nothing, |(c, ssct)| tell(Event::Looked(c, ssct))))
}

/// The one there is, on or off.
pub fn known(i: &Shell) -> Option<&Known> {
    match i.headset.as_ref()? {
        Now::Here(s) => Some(s),
        Now::NotAllowed => None,
    }
}

pub fn flag(i: &Shell, which: Flag) -> Option<(bool, Message)> {
    let c = i.set.headset.config.as_ref()?;
    let on = match which {
        Flag::Switch => c.autoswitch,
        Flag::Back => c.restore_output,
        Flag::Mix => c.chatmix,
        Flag::Invert => c.chatmix_invert,
    };
    Some((on, tell(Event::Flag(which))))
}

/// In short, for the page with all the devices.
pub fn summary(s: &Known) -> String {
    match s.battery {
        Some(b) if s.charging => format!("{b}% · {}", t("Charging")),
        Some(b) => format!("{b}%"),
        None if s.on => t("On").to_owned(),
        None => t("Off").to_owned(),
    }
}

pub fn update(i: &mut Shell, e: Event) -> Task<Message> {
    let s = &mut i.set.headset;
    let change: Box<dyn FnOnce(&mut Config)> = match e {
        Event::Looked(c, ssct) => {
            (s.config, s.ssct) = (c, ssct);
            return Task::none();
        }
        Event::Typed(text) => {
            s.typed = Some(text.chars().take(300).collect());
            return Task::none();
        }
        Event::TakeOver => {
            let (take, paths) = (|| drg_core::apply::run_quiet(SSCT[0], &SSCT[1..]), i.paths.clone());
            return Task::perform(job(move || (take(), headset::changed(), Config::load(&paths).ok(), headset::is_ssct_running())), |r| r.map_or(Message::Nothing, |(.., c, ssct)| tell(Event::Looked(c, ssct))));
        }
        Event::Enter => {
            let Some(text) = s.typed.take() else { return Task::none() };
            Box::new(move |c| c.chat_apps = text.split(',').map(|a| a.trim().to_lowercase()).filter(|a| !a.is_empty()).collect())
        }
        Event::Flag(which) => Box::new(move |c| {
            let f = match which {
                Flag::Switch => &mut c.autoswitch,
                Flag::Back => &mut c.restore_output,
                Flag::Mix => &mut c.chatmix,
                Flag::Invert => &mut c.chatmix_invert,
            };
            *f = !*f;
        }),
        Event::Voice(v) => Box::new(move |c| c.sidetone = Some(v)),
        Event::Idle(m) => Box::new(move |c| c.inactive_minutes = Some(m)),
        Event::Preset(p) => Box::new(move |c| c.eq_preset = Some(p)),
    };
    match Config::change(&i.paths, change) {
        Ok(c) => {
            i.set.headset.config = Some(c);
            headset::changed();
        }
        Err(e) => eprintln!("{e}"),
    }
    Task::none()
}

/// As it is called inside the headset.
fn preset_name(name: &str) -> String {
    match name {
        "Flat" => t("Flat"),
        "Bass" => t("Bass"),
        "Focus" => t("Focus"),
        "Smiley" => t("Smiley"),
        other => other,
    }
    .to_owned()
}

fn hero<'a>(i: &Shell, h: &Known) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let mut words = column![e.label(h.name.clone(), 19.0, c.text, true)].spacing(12).width(Length::Fill);
    words = match h.battery {
        Some(b) => words.push(column![e.label(format!("{b}%"), 22.0, c.text, true), e.label(if h.charging { t("Charging") } else { t("Battery") }, 14.0, c.muted, false)].spacing(2)),
        None if h.on => words,
        None => words.push(note(i, t("It is off. What you choose here gets to it when it turns on."), false)),
    };
    let drawing = container(icon(ico::HEADPHONES, 92.0, color(if h.on { c.accent } else { c.muted }))).center_x(118).center_y(118);
    e.piece(CONTROL).fill(color(c.raised).scale_alpha(0.4)).around(container(row![drawing, words].spacing(14).align_y(Center)).padding(16).width(Length::Fill))
}

/// Where the dial is: the chat on one side and everything else on the other.
fn dial<'a>(i: &Shell, at: u8, inverted: bool) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let at = f32::from(if inverted { 128 - at.min(128) } else { at }) / 128.0;
    inset(row![e.label(t("Chat"), 15.0, c.muted, false), e.meter(at, false, 12.0), e.label(t("Game and the rest"), 15.0, c.muted, false)].spacing(12).align_y(Center))
}

pub fn view<'a>(i: &Shell) -> Piece<'a> {
    let (e, c, s) = (&i.e, &i.e.theme.colors, &i.set.headset);
    let h = match &i.headset {
        Some(Now::Here(h)) => h,
        Some(Now::NotAllowed) => return note(i, t("There is no permission to talk to the headset. Update drg, in Updates, to have it."), true),
        None => return note(i, t("There is no headset plugged in, or drg does not know it."), false),
    };
    let mut all = column![hero(i, h)].spacing(16);
    if s.ssct {
        let what = note(i, t("ssct is running and does this on its own. drg can do it instead, with the settings you had."), false);
        all = all.push(card(i, vec![inset(row![container(what).width(Length::Fill), small_button(i, t("Let drg do it"), true, tell(Event::TakeOver))].spacing(12).align_y(Center))]));
    }
    let Some(now) = &s.config else { return all.push(note(i, t("The settings of ssct cannot be read: ~/.config/ssct/config.toml"), true)).into() };

    let sound = vec![told_switch(i, Opt::HeadsetSwitch, t("Without touching anything, as soon as it connects")), told_switch(i, Opt::HeadsetBack, t("To the one that was there before"))];
    all = all.push(card(i, sound));

    if h.dial.is_some() || !h.on {
        let mut mix = vec![told_switch(i, Opt::ChatMix, t("The wheel of the headset turns up the chat and turns down the rest, or the other way around"))];
        if now.chatmix {
            mix.extend(h.dial.map(|d| dial(i, d, now.chatmix_invert)));
            mix.push(told_switch(i, Opt::ChatMixInvert, t("If the chat goes up when you wanted the game")));
            let typed = s.typed.clone().unwrap_or_else(|| now.chat_apps.join(", "));
            let field = entry(i, "chat-apps", "discord, mumble", &typed, false, |q| tell(Event::Typed(q)), tell(Event::Enter));
            let save = s.typed.is_some().then(|| small_button(i, t("Save"), true, tell(Event::Enter)));
            mix.push(at(i, Opt::ChatApps, column![e.label(Opt::ChatApps.name(), 16.0, c.text, false), row![field, save].spacing(8)].spacing(8)));
        }
        all = all.push(card(i, mix));
    }

    let mut inside = Vec::new();
    if h.sidetone {
        let names = [t("Off"), t("Low"), t("Medium"), t("High")];
        // ssct kept any figure in between.
        let step = now.sidetone.map(|s| (s / 32).min(3));
        inside.push(choices(i, Opt::Voice, VOICE.into_iter().zip(names).enumerate().map(|(n, (v, name))| (name.to_owned(), step == Some(n as u8), tell(Event::Voice(v)))).collect()));
    }
    if h.off_after {
        let name = |m: u32| if m == 0 { t("Never").to_owned() } else { tf("{} min", &[&m]) };
        inside.push(choices(i, Opt::Idle, IDLE.map(|m| (name(m), now.inactive_minutes == Some(m), tell(Event::Idle(m)))).into()));
    }
    if !h.presets.is_empty() {
        inside.push(choices(i, Opt::HeadsetPreset, h.presets.iter().enumerate().map(|(n, p)| (preset_name(p), now.eq_preset == Some(n as u8), tell(Event::Preset(n as u8)))).collect()));
        inside.push(inset(note(i, t("This one is inside the headset. The one of the sound panel is another, for any output: better to use only one of them."), false)));
    }
    let unknown = (h.sidetone && now.sidetone.is_none()) || (h.off_after && now.inactive_minutes.is_none()) || (!h.presets.is_empty() && now.eq_preset.is_none());
    if !inside.is_empty() {
        all = all.push(card(i, inside));
        all = all.push(unknown.then(|| note(i, t("The headset does not say what it has now. Where nothing is marked, it stays as it was."), false)));
    }
    all.into()
}

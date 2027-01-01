//! Settings, Shortcuts: what each combination of keys does.

use drg_core::{
    apply::run_quiet,
    i18n::{t, tf, tr},
    shortcuts::{self, Action, Keys},
};
use iced::{
    Alignment::Center,
    Color, Padding, Subscription, Task, event,
    keyboard::{self, Key, Modifiers, key::Named},
    widget::{column, container, row},
};
use shell::{
    apps,
    latest::Latest,
    look::{CONTROL, color},
};

use super::{note, save, search, send, title};
use crate::{
    Message, Piece, Setting, Shell,
    panels::{app_icon, gap, small_button},
};

/// Applications in view while one is looked for.
const MOST: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trouble {
    /// It cannot be a shortcut.
    Useless,
    /// It was pressed without Super or Alt.
    Bare,
}

/// The shortcut that is open, by its name.
#[derive(Default)]
pub struct State {
    open: Option<String>,
    /// The next keys are for it.
    listening: bool,
    /// The ones that were pressed, if another has them.
    taken: Option<Keys>,
    trouble: Option<Trouble>,
    /// An application is being chosen, to give it one.
    adding: bool,
}

impl State {
    pub fn is_listening(&self) -> bool {
        self.listening
    }

    pub fn closed(&mut self) {
        if self.listening {
            hold(false);
        }
        *self = Self::default();
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    /// Opens one, or closes it.
    Open(String),
    /// Starts choosing an application, or leaves it.
    Add,
    Pressed(Key, Modifiers),
    /// Those keys, although another has them.
    Take,
    Usual,
    None,
    AllUsual,
}

/// Every key that is pressed.
pub fn listen() -> Subscription<Message> {
    event::listen_with(|e, _, _| match e {
        iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => Some(of(Event::Pressed(key, modifiers))),
        _ => None,
    })
}

fn of(e: Event) -> Message {
    send(super::Event::Shortcuts(e))
}

/// Meanwhile Hyprland leaves its shortcuts alone, or the new one would do its old job: see
/// the end of hypr/shortcuts.lua.
fn hold(on: bool) {
    static HOLD: Latest<bool> = Latest::new();
    HOLD.run(on, |on| run_quiet("hyprctl", &["dispatch", if on { "hl.dsp.submap('drg-keys')" } else { "hl.dsp.submap('reset')" }]));
}

/// The name that `Keys` gives it. `None`: it is not for a shortcut.
fn name_of(key: &Key) -> Option<&str> {
    Some(match key {
        Key::Character(c) => c,
        Key::Named(Named::Space) => "Space",
        Key::Named(Named::Enter) => "Enter",
        Key::Named(Named::Escape) => "Esc",
        Key::Named(Named::Tab) => "Tab",
        Key::Named(Named::Delete) => "Del",
        Key::Named(Named::Backspace) => "Backspace",
        Key::Named(Named::Insert) => "Insert",
        Key::Named(Named::Home) => "Home",
        Key::Named(Named::End) => "End",
        Key::Named(Named::PageUp) => "PageUp",
        Key::Named(Named::PageDown) => "PageDown",
        Key::Named(Named::F1) => "F1",
        Key::Named(Named::F2) => "F2",
        Key::Named(Named::F3) => "F3",
        Key::Named(Named::F4) => "F4",
        Key::Named(Named::F5) => "F5",
        Key::Named(Named::F6) => "F6",
        Key::Named(Named::F7) => "F7",
        Key::Named(Named::F8) => "F8",
        Key::Named(Named::F9) => "F9",
        Key::Named(Named::F10) => "F10",
        Key::Named(Named::F11) => "F11",
        Key::Named(Named::F12) => "F12",
        _ => return None,
    })
}

fn is_held(key: &Key) -> bool {
    matches!(key, Key::Named(Named::Super | Named::Meta | Named::Hyper | Named::Control | Named::Alt | Named::AltGraph | Named::Shift | Named::CapsLock | Named::NumLock | Named::Fn))
}

pub fn update(i: &mut Shell, event: Event) -> Task<Message> {
    let actions = crate::all_shortcuts(i);
    let s = &mut i.set.keys;
    let chosen = &i.e.settings.shortcuts;
    match event {
        Event::Open(name) => {
            let same = s.open.as_ref() == Some(&name);
            s.closed();
            if !same {
                (s.open, s.listening) = (Some(name), true);
                hold(true);
            }
        }
        Event::Add => {
            let on = !s.adding;
            s.closed();
            s.adding = on;
            i.set.typed = String::new();
            return if on { iced::widget::operation::focus("choice") } else { Task::none() };
        }
        // One last key may come late.
        Event::Pressed(..) if !s.listening => {}
        Event::Pressed(Key::Named(Named::Escape), m) if m.is_empty() => s.closed(),
        Event::Pressed(key, _) if is_held(&key) => {}
        Event::Pressed(key, m) => {
            let held = [m.logo(), m.control(), m.alt(), m.shift()];
            match name_of(&key).and_then(|k| Keys::new(held, k)) {
                Some(keys) => return propose(i, keys),
                None => s.trouble = Some(if m.logo() || m.alt() { Trouble::Useless } else { Trouble::Bare }),
            }
        }
        Event::Take => {
            if let (Some(name), Some(keys)) = (&s.open, &s.taken) {
                let changes = shortcuts::give(&actions, chosen, name, keys);
                s.closed();
                return save(Setting::Shortcuts(changes));
            }
        }
        Event::Usual => {
            let usual = actions.iter().find(|a| a.name.is_some() && a.name == s.open).and_then(Action::usual);
            return usual.map_or_else(Task::none, |keys| propose(i, keys));
        }
        Event::None => {
            if let Some(name) = s.open.clone() {
                s.closed();
                // That of an application goes away.
                let keys = (!is_app(&name)).then(String::new);
                return save(Setting::Shortcuts(vec![(name, keys)]));
            }
        }
        Event::AllUsual => {
            let all = chosen.keys().filter(|n| !is_app(n)).map(|name| (name.clone(), None)).collect();
            s.closed();
            return save(Setting::Shortcuts(all));
        }
    }
    Task::none()
}

/// Whether that shortcut was added to open an application.
fn is_app(name: &str) -> bool {
    shortcuts::file_of(name).is_some()
}

/// What it does, in the language of the desktop. The applications know theirs.
fn called(a: &Action) -> String {
    if a.file().is_some() { a.what.clone() } else { tr(&a.what) }
}

/// Those keys for the one that is open, or a question if another has them.
fn propose(i: &mut Shell, keys: Keys) -> Task<Message> {
    let actions = crate::all_shortcuts(i);
    let s = &mut i.set.keys;
    let Some(name) = s.open.clone() else { return Task::none() };
    let chosen = &i.e.settings.shortcuts;
    let other = shortcuts::owner(&actions, chosen, &keys).filter(|a| a.name.as_ref() != Some(&name));
    let changes = other.is_none().then(|| shortcuts::give(&actions, chosen, &name, &keys));
    s.closed();
    match changes {
        Some(c) => save(Setting::Shortcuts(c)),
        None => {
            (s.open, s.taken) = (Some(name), Some(keys));
            Task::none()
        }
    }
}

pub fn view(i: &Shell) -> Piece<'_> {
    let (e, c, s) = (&i.e, &i.e.theme.colors, &i.set.keys);
    let chosen = &e.settings.shortcuts;
    let mut all = column![title(i, t("Shortcuts")), note(i, t("Choose one and press its new keys. They stay as you leave them when drg updates."), false)].spacing(16);
    let mut actions = crate::all_shortcuts(i);
    // One that is getting its first keys.
    let fresh = s.open.as_deref().filter(|n| !chosen.contains_key(*n)).and_then(shortcuts::file_of);
    if let Some(app) = fresh.and_then(|f| i.apps.iter().find(|a| a.file == f)) {
        actions.insert(0, Action::app(&app.file, &app.name));
    }
    let heading = |name: &str| container(e.label(tr(name), 15.0, c.muted, true)).padding(Padding { top: 12.0, bottom: 4.0, left: 14.0, right: 0.0 });
    let mut rows = column![heading("Applications")].spacing(2);
    let mut group = "Applications".to_owned();
    for a in actions {
        let Some(name) = &a.name else { continue };
        if a.group != group {
            if group == "Applications" {
                rows = rows.push(add(i));
            }
            group.clone_from(&a.group);
            rows = rows.push(heading(&group));
        }
        let is_open = s.open.as_ref() == Some(name);
        let (keys, col) = match a.shown(chosen) {
            _ if is_open && s.listening => (t("Press the keys...").to_owned(), c.accent),
            Some(k) => (k, if chosen.contains_key(name) { c.accent } else { c.text }),
            None => (t("No shortcut").to_owned(), c.muted),
        };
        let cells = row![e.label(called(&a), 16.0, c.text, false), gap(), e.label(keys, 16.0, col, true)].align_y(Center).padding([0, 14]).height(42);
        rows = rows.push(e.piece(CONTROL).fill(if is_open { color(c.raised) } else { Color::TRANSPARENT }).hover(color(c.raised)).on_press(of(Event::Open(name.clone()))).around(cells));
        if is_open {
            rows = rows.push(container(opened(i, &a)).padding(Padding { top: 8.0, bottom: 14.0, left: 14.0, right: 0.0 }));
        }
    }
    all = all.push(rows);
    if chosen.keys().any(|n| !is_app(n)) {
        all = all.push(row![small_button(i, t("All as they came"), false, of(Event::AllUsual))]);
    }
    all.push(note(i, t("The numbers, the arrows, the comma, the period, Print and the mouse always do the same."), false)).into()
}

/// To give one to an application: a button, and then the ones there are.
fn add(i: &Shell) -> Piece<'_> {
    let (e, c, s) = (&i.e, &i.e.theme.colors, &i.set.keys);
    let button = small_button(i, if s.adding { t("Cancel") } else { t("New shortcut for an application") }, false, of(Event::Add));
    let mut all = column![].spacing(8).padding(Padding { top: 8.0, bottom: 8.0, left: 14.0, right: 0.0 });
    if s.adding {
        // The most used first.
        let hits = apps::find(&i.apps, &i.set.typed, |n| i.uses.get(n).copied().unwrap_or(0));
        let choose = |a: &apps::App| of(Event::Open(Action::app(&a.file, &a.name).name.unwrap_or_default()));
        all = all.push(search(i, t("Search an application"), hits.first().map_or(Message::Nothing, |a| choose(a))));
        if hits.is_empty() {
            all = all.push(note(i, t("Nothing by that name."), false));
        }
        all = all.push(column(hits.into_iter().take(MOST).map(|a| {
            let cells = row![app_icon(i, a, 24.0), e.label(a.name.clone(), 16.0, c.text, false), gap()].spacing(12).align_y(Center).padding([0, 14]).height(40);
            e.piece(CONTROL).hover(color(c.raised)).on_press(choose(a)).around(cells)
        })).spacing(2));
    }
    all.push(button).into()
}

/// What can be done with the one that is open.
fn opened<'a>(i: &'a Shell, a: &Action) -> Piece<'a> {
    let (s, chosen) = (&i.set.keys, &i.e.settings.shortcuts);
    if let Some(keys) = &s.taken {
        let other = shortcuts::owner(&crate::all_shortcuts(i), chosen, keys).map(called).unwrap_or_default();
        let buttons = row![small_button(i, t("Use them here"), true, of(Event::Take)), small_button(i, t("Leave it"), false, of(Event::Open(a.name.clone().unwrap_or_default())))].spacing(8);
        return column![note(i, tf("{} is taken: {}.", &[&keys.shown(), &other]), true), buttons].spacing(10).into();
    }
    let told = match s.trouble {
        Some(Trouble::Useless) => note(i, t("Those keys are not for choosing. Try others."), true),
        Some(Trouble::Bare) => note(i, t("They need Super or Alt."), true),
        None => note(i, t("With Super or Alt, and Ctrl or Shift if you like. Esc leaves it as it was."), false),
    };
    let mut buttons = row![].spacing(8);
    let now = shortcuts::keys_of(a, chosen);
    if let Some(usual) = a.usual().filter(|u| now.as_ref() != Some(u)) {
        let text = i.e.label(tf("Back to {}", &[&usual.shown()]), 16.0, i.e.theme.colors.text, true);
        buttons = buttons.push(i.e.button(container(text).padding([0, 15]).center_y(42), false, of(Event::Usual)));
    }
    if now.is_some() {
        buttons = buttons.push(small_button(i, if a.file().is_some() { t("Remove") } else { t("Without shortcut") }, false, of(Event::None)));
    }
    column![told, buttons.wrap()].spacing(10).into()
}

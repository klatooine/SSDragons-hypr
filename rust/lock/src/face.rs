//! What is seen when locking and logging in: wallpaper, time and where to type.

use iced::{
    Alignment::Center,
    Color, Element, Event, Length, Padding,
    alignment::Vertical,
    keyboard::{self, key::Named},
    widget::{Space, Stack, column, container, row, shader},
};
use shell::{
    scene::SceneView,
    look::{Look, Shape, color},
    icons::{self, icon},
    names::{month, weekday},
};
use drg_core::{
    i18n::{t, tf},
    settings::Prefs,
    theme::Theme,
    wallpapers,
};
use jiff::Zoned;

use scenes::Material;

use crate::secret::Secret;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Waiting,
    Checking,
    Wrong,
}

pub struct Face {
    pub e: Look,
    pub wallpaper: Option<SceneView>,
    /// The screensaver, while it covers everything.
    pub scene: Option<SceneView>,
    pub user: String,
    pub secret: Secret,
    pub phase: Phase,
    pub says: Option<String>,
    pub now: Zoned,
    pub caps: bool,
}

/// What the person did with the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    Nothing,
    Typed,
    Submit,
}

impl Face {
    pub fn new(theme: Theme, prefs: Prefs, user: String) -> Self {
        // Without a wallpaper it works all the same, over a plain color.
        let wallpaper = wallpapers::current(&theme, &prefs).and_then(|w| Material::still(&w.path).inspect_err(|e| eprintln!("{e}")).ok());
        Self {
            e: Look::new(theme, prefs),
            wallpaper: wallpaper.map(|m| SceneView::new(m, 0.0, true)),
            scene: None,
            user,
            secret: Secret::default(),
            phase: Phase::Waiting,
            says: None,
            now: Zoned::now(),
            caps: false,
        }
    }

    pub fn key(&mut self, event: &Event) -> Gesture {
        let Event::Keyboard(keyboard::Event::KeyPressed { key, text, modifiers, .. }) = event else { return Gesture::Nothing };
        if self.phase == Phase::Checking {
            return Gesture::Nothing;
        }
        match key {
            keyboard::Key::Named(Named::Enter) if self.secret.letters() > 0 => return Gesture::Submit,
            keyboard::Key::Named(Named::Backspace) if modifiers.control() => self.secret.clear(),
            keyboard::Key::Named(Named::Backspace) => self.secret.backspace(),
            keyboard::Key::Named(Named::Escape) => self.secret.clear(),
            _ if modifiers.control() || modifiers.alt() && !modifiers.shift() && text.is_none() || modifiers.logo() => return Gesture::Nothing,
            _ => match text {
                Some(t) => {
                    self.secret.type_text(t);
                    // A single capital letter without Shift: caps lock is on.
                    let mut l = t.chars();
                    if let (Some(c), None) = (l.next(), l.next())
                        && c.is_alphabetic()
                    {
                        self.caps = c.is_uppercase() != modifiers.shift();
                    }
                }
                None => return Gesture::Nothing,
            },
        }
        (self.phase, self.says) = (Phase::Waiting, None);
        Gesture::Typed
    }

    pub fn view<'a, M: Clone + 'static>(&'a self, footer: Option<Element<'a, M>>) -> Element<'a, M> {
        // What the screensaver hides does not need drawing.
        if let Some(s) = self.scene.as_ref().filter(|s| s.covers()) {
            return shader(s).width(Length::Fill).height(Length::Fill).into();
        }
        let (e, c) = (&self.e, &self.e.theme.colors);
        let a = &self.now;
        let time = e.sign(format!("{:02}:{:02}", a.hour(), a.minute()), 128.0, c.text, true);
        let day = weekday(a.weekday().to_monday_zero_offset() as usize);
        let date = e.sign(tf("{}, {} {}", &[&day, &a.day(), &month(a.month() as usize - 1)]), 22.0, c.text, false);

        let dots: Element<'a, M> = match (self.secret.letters(), self.phase) {
            (_, Phase::Checking) => e.label(t("One moment…"), 17.0, c.muted, false).into(),
            (0, _) => e.label(t("Password"), 17.0, c.muted, false).into(),
            // Past a certain point it does not tell how many there really are.
            (n, _) => row((0..n.min(20)).map(|_| e.piece::<M>(Shape(5.0, 3.0)).fill(color(c.accent)).around(Space::new().width(10).height(10)))).spacing(7).align_y(Center).into(),
        };
        let border = if self.phase == Phase::Wrong { c.alert } else { c.edge };
        let field = row![icon(icons::PADLOCK, 20.0, color(if self.phase == Phase::Wrong { c.alert } else { c.accent })), dots].spacing(14).align_y(Center).padding([0, 22]).height(58).width(380);
        let field = e.piece(Shape(22.0, 14.0)).fill(e.translucent(c.panel)).border(vec![color(border)], 1.5).around(field);
        let says = match (&self.says, self.caps) {
            (Some(t), _) => e.label(t.clone(), 16.0, c.alert, true),
            (None, true) => e.label(t("Caps lock is on"), 16.0, c.muted, false),
            _ => e.label("", 16.0, c.muted, false),
        };
        let bottom = column![e.label(self.user.clone(), 20.0, c.text, true), field, container(says).height(24)].push(footer).spacing(14).align_x(Center);

        let top = container(column![time, date].align_x(Center)).center_x(Length::Fill).padding(Padding { top: 90.0, ..Padding::ZERO });
        let bottom = container(bottom).center_x(Length::Fill).height(Length::Fill).align_y(Vertical::Bottom).padding(Padding { bottom: 90.0, ..Padding::ZERO });
        let veil = color(c.window).scale_alpha(0.38);
        let veil = container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::Style::default().background(veil));
        let base = color(c.window);
        let base = container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::Style::default().background(Color { a: 1.0, ..base }));
        let mut layers = Stack::new().push(base);
        if let Some(f) = &self.wallpaper {
            layers = layers.push(shader(f).width(Length::Fill).height(Length::Fill));
        }
        layers = layers.push(veil).push(top).push(bottom);
        if let Some(s) = &self.scene {
            layers = layers.push(shader(s).width(Length::Fill).height(Length::Fill));
        }
        layers.width(Length::Fill).height(Length::Fill).into()
    }
}

pub fn fonts() -> Vec<std::borrow::Cow<'static, [u8]>> {
    macro_rules! fonts {
        ($($f:literal),*) => { vec![$(include_bytes!(concat!("../../../fonts/", $f)).as_slice().into()),*] };
    }
    fonts!("Nunito-600.ttf", "Nunito-700.ttf", "ChakraPetch-SemiBold.ttf", "ChakraPetch-Bold.ttf", "JetBrainsMono-500.ttf", "JetBrainsMono-700.ttf", "Bangers-Regular.ttf")
}

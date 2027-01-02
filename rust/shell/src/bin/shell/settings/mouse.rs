//! Settings, Mouse: the DPI and the polling rate of those that drg knows, and the pointer of any.

use drg_core::{
    i18n::{t, tf},
    mouse::{self, Choice, Model, Problem, Seen},
    settings as prefs, system,
};
use iced::{
    Alignment::Center,
    Length, Task,
    widget::{column, container, operation, row},
};
use shell::{
    feeds::job,
    icons::{self as ico, icon},
    look::{CONTROL, color},
};

use super::{Opt, at, buttons, card, choices, inset, note, send, slider, switch, told_switch, words};
use crate::{
    Message, Piece, Setting, Shell,
    panels::{entry, gap, small_button},
};

const GUIDE: &[&str] = &["xdg-open", "https://github.com/klatooine/SSDragons-hypr/blob/main/devices/README.md"];
/// Dragging, in figures that are easy to say.
const ROUND: f32 = 50.0;
/// More of them would not fit.
const MOST_SAVED: usize = 8;

/// One that drg knows, and how it is if it answers.
type Here = (Model, Result<Seen, Problem>);

#[derive(Default)]
pub struct State {
    /// `None`: there is none, or it is not known yet.
    now: Option<Here>,
    /// What those that are plugged in are called.
    names: Vec<String>,
    /// It is being written. What is chosen meanwhile waits for its turn.
    busy: bool,
    next: Option<Option<Choice>>,
    typed: Option<String>,
    failed: Option<Problem>,
}

impl State {
    pub fn closed(&mut self) {
        (self.failed, self.typed) = (None, None);
    }

    pub fn answers(&self) -> bool {
        self.seen().is_some()
    }

    fn seen(&self) -> Option<(&Model, &Seen)> {
        let (m, s) = self.now.as_ref()?;
        Some((m, s.as_ref().ok()?))
    }

    /// For the page with all the devices.
    pub fn name(&self) -> Option<&str> {
        self.now.as_ref().map(|(m, _)| m.name.as_str()).or(self.names.first().map(String::as_str))
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    Look,
    Seen(Option<Box<Here>>, Vec<String>),
    /// `None`: what the profile kept in the mouse says.
    Choose(Option<Choice>),
    Typed(String),
    Enter,
    /// Adds a DPI to the saved ones, or takes it away.
    Save(u16),
    /// What there is during a game. `None`: the same as without one.
    Game(Option<Choice>),
    Done(Model, Option<Choice>, Result<(), Problem>),
}

fn tell(e: Event) -> Message {
    send(super::Event::Mouse(e))
}

pub fn look(i: &Shell) -> Task<Message> {
    let paths = i.paths.clone();
    Task::perform(job(move || (mouse::look(&paths).map(Box::new), system::mice())), |s| s.map_or(Message::Nothing, |(here, names)| tell(Event::Seen(here, names))))
}

fn usual(i: &Shell, m: &Model, seen: &Seen) -> (Choice, bool) {
    mouse::without_game(&i.e.settings, &m.id, seen, i.game)
}

pub fn now(i: &Shell, o: Opt) -> Option<String> {
    let (m, seen) = i.set.mouse.seen()?;
    let (desk, game) = (usual(i, m, seen).0, i.e.settings.game_mice.get(&m.id));
    Some(match o {
        Opt::Dpi => desk.dpi.to_string(),
        Opt::PollingRate => format!("{} Hz", desk.rate),
        Opt::GameDpi => game?.dpi.to_string(),
        Opt::GameRate => format!("{} Hz", game?.rate),
        _ => return None,
    })
}

/// The one that turns on other values for the games: to begin with, the ones of now.
pub fn in_games(i: &Shell) -> Option<(bool, Message)> {
    let (m, seen) = i.set.mouse.seen()?;
    let on = i.e.settings.game_mice.contains_key(&m.id);
    Some((on, tell(Event::Game((!on).then_some(seen.now)))))
}

fn keep(i: &mut Shell, game: bool, id: &str, want: Option<Choice>) {
    match prefs::set_mouse(&i.paths, id, game, want) {
        Ok(p) => i.e.settings = p,
        Err(e) => eprintln!("{e}"),
    }
}

fn write(i: &mut Shell, model: Model, want: Option<Choice>) -> Task<Message> {
    i.set.mouse.busy = true;
    let m = model.clone();
    Task::perform(job(move || mouse::put(&m, want)), move |r| r.map_or(Message::Nothing, |r| tell(Event::Done(model.clone(), want, r))))
}

pub fn update(i: &mut Shell, e: Event) -> Task<Message> {
    let s = &mut i.set.mouse;
    match e {
        Event::Look => return look(i),
        Event::Seen(now, names) => {
            s.names = names;
            // While it is being written, what was read is old.
            if !s.busy {
                s.now = now.map(|n| *n);
            }
        }
        Event::Choose(want) => {
            s.typed = None;
            let Some((model, _)) = s.seen() else { return Task::none() };
            let model = model.clone();
            if mouse::is_playing(&i.e.settings, &model.id, i.game) {
                // It goes to the mouse when the game ends.
                keep(i, false, &model.id, want);
                return Task::none();
            }
            let s = &mut i.set.mouse;
            // It shows at once; if it cannot be, it goes back.
            if let (Some((_, Ok(seen))), Some(w)) = (&mut s.now, want) {
                (seen.now, seen.by_itself) = (w, false);
            }
            s.failed = None;
            if s.busy {
                s.next = Some(want);
                return Task::none();
            }
            return write(i, model, want);
        }
        Event::Typed(text) => s.typed = Some(text.chars().filter(char::is_ascii_digit).take(5).collect()),
        Event::Enter => {
            let typed: Option<u32> = s.typed.take().and_then(|t| t.parse().ok());
            // Out of the field, so that the next letters go to the search.
            let out = operation::focus("nothing");
            let Some((m, seen)) = i.set.mouse.seen() else { return out };
            if let Some(dpi) = typed.and_then(|n| seen.dpis.nearest(n.min(u16::MAX.into()) as u16)) {
                let want = Choice { dpi, ..usual(i, m, seen).0 };
                return Task::batch([out, update(i, Event::Choose(Some(want)))]);
            }
            return out;
        }
        Event::Save(dpi) => {
            let mut all = i.e.settings.mouse_dpis.clone();
            if all.contains(&dpi) {
                all.retain(|d| *d != dpi);
            } else {
                all.push(dpi);
                all.sort_unstable();
            }
            match prefs::set_dpis(&i.paths, &all) {
                Ok(p) => i.e.settings = p,
                Err(e) => eprintln!("{e}"),
            }
        }
        Event::Game(want) => {
            let Some((model, _)) = s.seen() else { return Task::none() };
            let model = model.clone();
            keep(i, true, &model.id, want);
            if i.game {
                let (paths, prefs) = (i.paths.clone(), i.e.settings.clone());
                let now = job(move || mouse::put(&model, mouse::wanted(&prefs, &model.id, true)).map(|()| mouse::look(&paths).is_some()));
                return Task::perform(now, |_| tell(Event::Look));
            }
        }
        Event::Done(model, want, how) => {
            s.busy = false;
            if let Err(e) = how {
                // What the mouse did not accept is not kept.
                (s.failed, s.next) = (Some(e), None);
                return look(i);
            }
            // While it is being dragged, only the last one is written down.
            if let Some(next) = s.next.take() {
                return Task::done(tell(Event::Choose(next)));
            }
            keep(i, false, &model.id, want);
            // Its own profile may say anything.
            return if want.is_none() { look(i) } else { Task::none() };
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

/// Where a DPI is in the slider: from 400 to 800 there is as much as from 800 to 1600, which is
/// how the hand feels it.
fn place(dpi: u16, (low, high): (u16, u16)) -> f32 {
    let [dpi, low, high] = [dpi, low, high].map(|n| f32::from(n.max(1)).ln());
    if high > low { (dpi - low) / (high - low) } else { 0.0 }
}

fn placed(at: f32, (low, high): (u16, u16)) -> u16 {
    let (from, to) = (f32::from(low.max(1)), f32::from(high));
    let dpi = from * (to / from).powf(at.clamp(0.0, 1.0));
    ((dpi / ROUND).round() * ROUND).clamp(from, to) as u16
}

/// Its picture, its name and how it is.
fn hero<'a>(i: &Shell, m: &Model, seen: Option<&Seen>) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let fact = |figure: String, what: &'static str| -> Piece<'a> { column![e.label(figure, 22.0, c.text, true), e.label(what, 14.0, c.muted, false)].spacing(2).into() };
    let mut facts = row![].spacing(28);
    if let Some(b) = i.mouse {
        facts = facts.push(fact(format!("{}%", b.percent), if b.charging { t("Charging") } else { t("Battery") }));
    }
    if let Some(s) = seen {
        facts = facts.push(fact(s.now.dpi.to_string(), "DPI")).push(fact(format!("{} Hz", s.now.rate), t("Polling rate")));
    }
    let untried = (!m.tested).then(|| note(i, t("Nobody has tried drg with a real one yet. If something is wrong, tell us."), false));
    let words = column![e.label(m.name.clone(), 19.0, c.text, true), facts, untried].spacing(12).width(Length::Fill);
    e.piece(CONTROL).fill(color(c.raised).scale_alpha(0.4)).around(container(row![icon(ico::MOUSE_BIG, 118.0, color(c.accent)), words].spacing(14).align_y(Center)).padding(16).width(Length::Fill))
}

/// The DPI and the polling rate, which only some have.
fn own<'a>(i: &Shell, m: &Model, seen: &Seen) -> Vec<Piece<'a>> {
    let (e, c, a) = (&i.e, &i.e.theme.colors, &i.e.settings);
    let (desk, by_itself) = usual(i, m, seen);
    let choose = |dpi: u16, rate: u16| tell(Event::Choose(Some(Choice { dpi, rate })));
    let mut main = Vec::new();
    if let Some(ends) = seen.dpis.ends() {
        let typed = i.set.mouse.typed.clone().unwrap_or_else(|| desk.dpi.to_string());
        let (steps, rate) = (seen.dpis.clone(), desk.rate);
        let drag = e.slider(place(desk.dpi, ends), move |v| steps.nearest(placed(v, ends)).filter(|d| *d != desk.dpi).map_or(Message::Nothing, |d| choose(d, rate)));
        let figure = container(entry(i, "dpi", "", &typed, false, |q| tell(Event::Typed(q)), tell(Event::Enter))).width(104);
        main.push(at(i, Opt::Dpi, column![row![e.label(Opt::Dpi.name(), 16.0, c.text, false), gap(), figure].align_y(Center), drag].spacing(6)));
        let saved = a.mouse_dpis.iter().filter(|d| seen.dpis.nearest(**d) == Some(**d)).map(|d| (d.to_string(), *d == desk.dpi, choose(*d, desk.rate))).collect();
        let is_saved = a.mouse_dpis.contains(&desk.dpi);
        let change = (is_saved || a.mouse_dpis.len() < MOST_SAVED).then(|| {
            let what = if is_saved { tf("Remove {}", &[&desk.dpi]) } else { tf("Save {}", &[&desk.dpi]) };
            e.button(container(e.label(what, 16.0, c.text, false)).padding([0, 15]).center_y(42), false, tell(Event::Save(desk.dpi)))
        });
        main.push(at(i, Opt::SavedDpi, row![container(buttons(i, Opt::SavedDpi.name(), saved)).width(Length::Fill), change].spacing(8).align_y(iced::Alignment::End)));
    }
    main.push(choices(i, Opt::PollingRate, seen.rates.iter().map(|r| (r.to_string(), *r == desk.rate, choose(desk.dpi, *r))).collect()));
    if desk.rate > 1000 {
        main.push(inset(note(i, t("Above 1000 Hz the battery drains faster and games use more processor."), false)));
    }

    let mut game = vec![told_switch(i, Opt::GameMouse, t("When game mode goes off, the ones above come back"))];
    if let Some(g) = a.game_mice.get(&m.id) {
        let set = |dpi: u16, rate: u16| tell(Event::Game(Some(Choice { dpi, rate })));
        // Those at hand, and the one there is.
        let mut dpis: Vec<u16> = a.mouse_dpis.iter().copied().chain([desk.dpi, g.dpi]).filter(|d| seen.dpis.nearest(*d) == Some(*d)).collect();
        dpis.sort_unstable();
        dpis.dedup();
        game.push(choices(i, Opt::GameDpi, dpis.into_iter().map(|d| (d.to_string(), d == g.dpi, set(d, g.rate))).collect()));
        game.push(choices(i, Opt::GameRate, seen.rates.iter().map(|r| (r.to_string(), *r == g.rate, set(g.dpi, *r))).collect()));
    }

    let about = t("The mouse keeps the profile that G HUB stored in it. drg never writes over it: it gives the mouse its own values each time it wakes up.");
    let from = vec![("drg".to_owned(), !by_itself, if by_itself { choose(desk.dpi, desk.rate) } else { Message::Nothing }), (t("The mouse").to_owned(), by_itself, if by_itself { Message::Nothing } else { tell(Event::Choose(None)) })];
    vec![card(i, main), card(i, game), card(i, vec![choices(i, Opt::MouseProfile, from), inset(note(i, about, false))])]
}

/// The button to add one that is missing.
pub fn add<'a>(i: &Shell) -> Piece<'a> {
    row![words(i, t("Is something missing?"), t("Each device is a small file that anybody can add. The guide says how.")), small_button(i, t("Open the guide"), false, Message::Session(GUIDE))].spacing(12).align_y(Center).into()
}

pub fn view<'a>(i: &Shell) -> Piece<'a> {
    let (s, a) = (&i.set.mouse, &i.e.settings);
    let mut all = column![].spacing(16);
    let mut last = None;
    match &s.now {
        Some((m, Ok(seen))) => {
            all = all.push(hero(i, m, Some(seen))).push(s.failed.map(|p| note(i, why(p), true)));
            let mut cards = own(i, m, seen);
            // Who decides goes at the end.
            last = cards.pop();
            all = cards.into_iter().fold(all, |all, c| all.push(c));
        }
        Some((m, Err(p))) => all = all.push(hero(i, m, None)).push(row![container(note(i, why(*p), true)).width(Length::Fill), small_button(i, t("Try again"), false, tell(Event::Look))].spacing(12).align_y(Center)),
        None => {
            if let Some(name) = s.names.first() {
                let about = t("drg cannot change the DPI of this one yet. What is below works with any mouse.");
                all = all.push(card(i, vec![inset(column![i.e.label(name.clone(), 17.0, i.e.theme.colors.text, true), note(i, about, false)].spacing(4)), inset(add(i))]));
            }
        }
    }
    let speed = i64::from(a.mouse_speed);
    // In steps of five, and nothing in between.
    let to_speed = move |v: f32| Some((v * 20.0).round() as i64 * 5).filter(|s| *s != speed).map_or(Message::Nothing, |s| Message::Save(Setting::Number("mouse_speed", s)));
    let pointer = vec![
        slider(i, Opt::PointerSpeed, format!("{speed}%"), f32::from(a.mouse_speed) / 100.0, to_speed),
        told_switch(i, Opt::Acceleration, t("The faster the hand, the further the pointer goes. For games it is better without it.")),
        told_switch(i, Opt::Scroll, t("The page follows your finger on the wheel, as on a phone. The touchpad stays as it is.")),
        switch(i, Opt::LeftHanded),
    ];
    all.push(i.e.label(t("Pointer, with any mouse"), 16.0, i.e.theme.colors.text, true)).push(card(i, pointer)).push(last).into()
}

#[cfg(test)]
mod tests {
    use super::{place, placed};

    #[test]
    fn the_slider_goes_as_the_hand_feels_it() {
        let ends = (100, 32_000);
        assert_eq!((placed(0.0, ends), placed(1.0, ends)), (100, 32_000));
        for dpi in [400, 800, 1600, 3200, 12_800] {
            assert_eq!(placed(place(dpi, ends), ends), dpi);
        }
        let step = |a, b| place(b, ends) - place(a, ends);
        assert!((step(400, 800) - step(800, 1600)).abs() < 0.001);
        assert_eq!((place(800, (800, 800)), placed(0.5, (800, 800))), (0.0, 800));
    }
}

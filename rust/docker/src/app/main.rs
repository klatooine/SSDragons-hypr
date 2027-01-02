//! The window of Docker. It is drawn like the rest of the desktop and, besides the mouse,
//! everything is done with the keys of vim.

mod details;
mod say;
mod view;

use std::{
    collections::{BTreeMap, HashSet},
    process::ExitCode,
    time::Duration,
};

use docker::{
    ask::{Ask, Kind, Said, Waste, Wrong},
    link::{self, Closed, Link, News},
    world::{Container, Details, Load, Space, State, World},
};
use drg_core::{
    Failure, Res,
    apply::{self, run_quiet},
    i18n::{t, tf},
    paths::Paths,
};
use iced::{
    Event, Size, Subscription, Task, event,
    keyboard::{self, key::Named},
    widget::{operation, scrollable},
    window,
};
use serde_json::Value;
use shell::{apps, feeds, look::Look};

/// Of the window, as Hyprland knows it. The shortcut of the launcher has the same name.
const CLASS: &str = "drg-docker";

fn main() -> ExitCode {
    // With one already open, that one comes to the front: another would ask for the password again.
    if apply::tell("docker", "show").is_ok() {
        return ExitCode::SUCCESS;
    }
    let done = theme().and_then(|look| run(look).map_err(|e| Failure(format!("Cannot open the window: {e}"))));
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn theme() -> Res<Look> {
    let (_, theme, prefs) = apply::load(&Paths::from_env()?)?;
    Ok(Look::new(theme, prefs))
}

fn run(look: Look) -> iced::Result {
    let app = iced::application(move || App::new(look.clone()), App::update, view::window).title("Docker").subscription(App::listen).style(|app: &App, _| iced::theme::Style {
        background_color: app.e.translucent(app.e.theme.colors.window),
        text_color: shell::look::color(app.e.theme.colors.text),
    });
    let window = window::Settings {
        size: Size::new(1180.0, 760.0),
        min_size: Some(Size::new(420.0, 320.0)),
        transparent: true,
        platform_specific: window::settings::PlatformSpecific { application_id: CLASS.into(), ..Default::default() },
        ..Default::default()
    };
    shell::look::fonts().into_iter().fold(app, iced::Application::font).window(window).antialiasing(true).run()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Containers,
    Images,
    Volumes,
    Networks,
    Space,
}

impl Section {
    pub const ALL: [Self; 5] = [Self::Containers, Self::Images, Self::Volumes, Self::Networks, Self::Space];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    About,
    Logs,
}

/// How things are with Docker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    /// Waiting for the password.
    Password,
    /// It may be starting: until somebody asks for something, it is off.
    Starting,
    Ready,
    Closed(Closed),
    /// Somebody stopped it, or it does not start.
    Stopped(String),
}

/// What cannot be undone, before doing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub title: String,
    pub text: String,
    pub button: &'static str,
    asks: Vec<Ask>,
}

/// A row of the list: the name of a project of Compose, or one thing, by its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Project(String),
    One(String),
}

#[derive(Debug, Clone)]
pub enum Message {
    News(News),
    /// From `drg apply`, or from another that was going to open.
    Told(String),
    Happened(Event),
    Go(Section),
    Open(Row),
    Close,
    Tab(Tab),
    Typed(String),
    Found,
    Do(Vec<Ask>),
    Question(Question),
    Yes,
    No,
    ShowValues,
    Terminal(String),
    Web(u16),
    Copy(String),
    Moved(scrollable::Viewport),
    Forget,
    Again,
    Install,
    Beat,
}

pub struct App {
    pub e: Look,
    pub stage: Stage,
    link: Option<Link>,
    attempt: u32,
    pub world: World,
    pub space: Option<Space>,
    /// Something changed while it was being asked.
    looking: bool,
    stale: bool,
    pub section: Section,
    /// The row where the keys are.
    pub chosen: Option<Row>,
    /// Where it is in the list, for when it is removed.
    place: usize,
    /// Whether its details are in view.
    pub open: bool,
    pub tab: Tab,
    pub details: Option<Details>,
    pub show_values: bool,
    pub logs: Option<String>,
    /// Now and the time before, to know how much was used between them.
    pub load: BTreeMap<String, (Load, Option<Load>)>,
    pub q: String,
    /// Those something is being done with, by their id.
    pub busy: HashSet<String>,
    pub question: Option<Question>,
    pub failed: Option<String>,
    pub size: Size,
    focused: bool,
    /// How far down the list is, and how much of it fits.
    at: (f32, f32),
}

pub const LIST: &str = "list";
pub const SEARCH: &str = "search";
pub const ROW: f32 = 46.0;
pub const GAP: f32 = 2.0;

impl App {
    fn new(e: Look) -> Self {
        Self {
            e,
            stage: Stage::Password,
            link: None,
            attempt: 0,
            world: World::default(),
            space: None,
            looking: false,
            stale: false,
            section: Section::Containers,
            chosen: None,
            place: 0,
            open: false,
            tab: Tab::About,
            details: None,
            show_values: false,
            logs: None,
            load: BTreeMap::new(),
            q: String::new(),
            busy: HashSet::new(),
            question: None,
            failed: None,
            size: Size::new(1180.0, 760.0),
            focused: true,
            at: (0.0, 600.0),
        }
    }

    fn listen(&self) -> Subscription<Message> {
        let mut all = vec![
            Subscription::run_with(self.attempt, link::open).map(Message::News),
            Subscription::run(|| feeds::from_socket("docker")).map(Message::Told),
            event::listen_with(|event, status, _| {
                let wanted = match &event {
                    Event::Keyboard(keyboard::Event::KeyPressed { .. }) => status == event::Status::Ignored,
                    Event::Window(window::Event::Resized(_) | window::Event::Opened { .. } | window::Event::Focused | window::Event::Unfocused) => true,
                    _ => false,
                };
                wanted.then_some(Message::Happened(event))
            }),
        ];
        if self.stage == Stage::Ready && (self.section == Section::Containers || self.open) {
            // What nobody is looking at can wait a little more.
            all.push(iced::time::every(Duration::from_secs(if self.focused { 2 } else { 6 })).map(|_| Message::Beat));
        }
        Subscription::batch(all)
    }

    fn ask(&self, ask: &Ask) {
        if let Some(link) = &self.link {
            link.ask(ask);
        }
    }

    /// One at a time: when many things change at once, the last look sees them all.
    fn look(&mut self) {
        // Asking would start it again, and somebody has just stopped it.
        if matches!(self.stage, Stage::Stopped(_)) {
            return;
        }
        self.stale = self.looking;
        if !std::mem::replace(&mut self.looking, true) {
            self.ask(&Ask::Look);
        }
    }

    fn beat(&self) {
        let on: Vec<_> = self.world.containers.iter().filter(|c| matches!(c.state, State::Running | State::Unhealthy)).map(|c| c.id.clone()).collect();
        if !on.is_empty() && self.section == Section::Containers {
            self.ask(&Ask::Load(on));
        }
        if let Some(c) = self.container().filter(|_| self.open && self.tab == Tab::Logs) {
            self.ask(&Ask::Logs(c.id.clone()));
        }
    }

    /// The container that is chosen.
    pub fn container(&self) -> Option<&Container> {
        let Some(Row::One(id)) = &self.chosen else { return None };
        self.world.containers.iter().find(|c| c.id == *id).filter(|_| self.section == Section::Containers)
    }

    /// What is in the list, with what was typed.
    pub fn rows(&self) -> Vec<Row> {
        let q = self.q.trim().to_lowercase();
        let has = |words: &[&str]| q.is_empty() || words.iter().any(|w| w.to_lowercase().contains(&q));
        let w = &self.world;
        match self.section {
            Section::Containers => {
                let (mut all, mut project) = (Vec::new(), "");
                for c in w.containers.iter().filter(|c| has(&[&c.name, &c.image, &c.project])) {
                    if c.project != project {
                        project = &c.project;
                        // Those on their own need no name above, unless there are others.
                        all.push(Row::Project(c.project.clone()));
                    }
                    all.push(Row::One(c.id.clone()));
                }
                all
            }
            Section::Images => w.images.iter().filter(|i| has(&[&i.names.join(" "), &i.id])).map(|i| Row::One(i.id.clone())).collect(),
            Section::Volumes => w.volumes.iter().filter(|v| has(&[&v.name, &v.project])).map(|v| Row::One(v.name.clone())).collect(),
            Section::Networks => w.networks.iter().filter(|n| has(&[&n.name, &n.project])).map(|n| Row::One(n.id.clone())).collect(),
            Section::Space => Vec::new(),
        }
    }

    fn update(&mut self, m: Message) -> Task<Message> {
        match m {
            Message::News(n) => self.news(n),
            Message::Told(what) if what == "show" => {
                let way = format!("hl.dsp.focus({{ window = \"class:^({CLASS})$\" }})");
                std::thread::spawn(move || run_quiet("hyprctl", &["dispatch", &way]));
            }
            Message::Told(_) => match theme() {
                Ok(look) => self.e = look,
                Err(e) => eprintln!("{e}"),
            },
            Message::Happened(event) => return self.happened(event),
            Message::Go(section) => return self.go(section),
            Message::Open(row) => {
                self.choose(row);
                self.open = true;
                self.enter();
            }
            Message::Close => self.open = false,
            Message::Tab(tab) => {
                self.tab = tab;
                self.enter();
            }
            Message::Typed(q) => {
                self.q = q;
                self.place = 0;
                self.settle();
            }
            // With nothing by that name to go to, the keys go back to the list.
            Message::Found => return operation::focus("nothing"),
            Message::Do(asks) => self.order(asks),
            Message::Question(q) => self.question = Some(q),
            Message::Yes => {
                if let Some(q) = self.question.take() {
                    self.order(q.asks);
                }
            }
            Message::No => self.question = None,
            Message::ShowValues => self.show_values = !self.show_values,
            Message::Terminal(id) => {
                // The same door as always: sudo asks for the password there.
                let command = ["kitty", "--title", "Docker", "sudo", "docker", "exec", "-it", &id, "sh", "-c", "command -v bash >/dev/null && exec bash || exec sh"];
                self.start(&command);
            }
            Message::Web(port) => self.start(&["xdg-open", &format!("http://localhost:{port}")]),
            Message::Install => self.start(&["kitty", "--title", drg_core::NAME, "drg", "install"]),
            Message::Copy(text) => return iced::clipboard::write(text),
            Message::Moved(v) => self.at = (v.absolute_offset().y, v.bounds().height),
            Message::Forget => self.failed = None,
            Message::Again => self.again(),
            Message::Beat => self.beat(),
        }
        Task::none()
    }

    fn start(&mut self, command: &[&str]) {
        if let Err(e) = apps::start(command) {
            self.failed = Some(e.to_string());
        }
    }

    /// What is known about the one that is open, asked again.
    fn enter(&mut self) {
        let Some(id) = self.container().map(|c| c.id.clone()).filter(|_| self.open) else { return };
        self.ask(&if self.tab == Tab::Logs { Ask::Logs(id) } else { Ask::Inspect(id) });
    }

    fn choose(&mut self, row: Row) {
        if self.chosen.as_ref() != Some(&row) {
            (self.details, self.logs, self.show_values, self.failed) = (None, None, false, None);
            self.place = self.rows().iter().position(|r| *r == row).unwrap_or(0);
            self.chosen = Some(row);
            self.enter();
        }
    }

    /// The one that was chosen may be gone: the next one takes its place.
    fn settle(&mut self) {
        let rows = self.rows();
        if let Some(at) = self.chosen.as_ref().and_then(|c| rows.iter().position(|r| r == c)) {
            self.place = at;
            return;
        }
        self.open = false;
        // The names of the projects are for when somebody goes up to them.
        let is_one = |r: &&Row| matches!(r, Row::One(_));
        let (before, after) = rows.split_at(self.place.min(rows.len()));
        match after.iter().find(is_one).or_else(|| before.iter().rev().find(is_one)).cloned() {
            Some(row) => self.choose(row),
            None => self.chosen = None,
        }
    }

    fn go(&mut self, section: Section) -> Task<Message> {
        if self.section == section {
            return Task::none();
        }
        (self.section, self.open, self.chosen, self.place, self.at.0) = (section, false, None, 0, 0.0);
        self.q.clear();
        self.failed = None;
        self.settle();
        if matches!(section, Section::Space | Section::Volumes) {
            self.ask(&Ask::Space);
        }
        operation::scroll_to(LIST, scrollable::AbsoluteOffset { x: None, y: Some(0.0) })
    }

    fn order(&mut self, asks: Vec<Ask>) {
        self.failed = None;
        for ask in asks {
            if self.busy.insert(key(&ask)) {
                self.ask(&ask);
            }
        }
    }

    fn again(&mut self) {
        if self.link.is_some() {
            self.stage = Stage::Starting;
            self.looking = false;
            self.look();
        } else {
            self.stage = Stage::Password;
            self.attempt += 1;
        }
    }

    fn news(&mut self, news: News) {
        match news {
            News::Open(link) => {
                self.link = Some(link);
                self.again();
            }
            News::Closed(why) => {
                (self.link, self.looking, self.stage) = (None, false, Stage::Closed(why));
                self.busy.clear();
            }
            News::Said(Said::Hello) => {}
            News::Said(Said::Changed) => {
                self.look();
                self.enter();
                if matches!(self.section, Section::Space | Section::Volumes) {
                    self.ask(&Ask::Space);
                }
            }
            News::Said(Said::Gone) => self.stage = Stage::Stopped(String::new()),
            News::Said(Said::Answer(ask, answer)) => self.answer(&ask, answer),
        }
    }

    fn answer(&mut self, ask: &Ask, answer: Result<Value, Wrong>) {
        if ask.changes() {
            self.busy.remove(&key(ask));
            // Docker tells it too, except for what it throws away to build.
            self.look();
            if self.section == Section::Space {
                self.ask(&Ask::Space);
            }
        }
        let v = match answer {
            Ok(v) => v,
            Err(wrong) => return self.wrong(ask, wrong),
        };
        let open = self.container().map(|c| c.id.as_str());
        match ask {
            Ask::Look => {
                self.looking = false;
                let world = World::of(&v);
                self.load.retain(|id, _| world.containers.iter().any(|c| c.id == *id && c.state.is_on()));
                self.world = world;
                self.settle();
                if self.stage != Stage::Ready {
                    self.stage = Stage::Ready;
                    self.ask(&Ask::Watch);
                    self.beat();
                    self.enter();
                }
                if self.stale {
                    self.look();
                }
            }
            Ask::Space => self.space = Some(Space::of(&v, &self.world)),
            Ask::Load(_) => {
                for (id, now) in serde_json::from_value::<BTreeMap<String, Load>>(v).unwrap_or_default() {
                    let before = self.load.get(&id).map(|(l, _)| *l);
                    self.load.insert(id, (now, before));
                }
            }
            Ask::Inspect(id) if open == Some(id) => self.details = Some(Details::of(&v)),
            Ask::Logs(id) if open == Some(id) => self.logs = v.as_str().map(|t| t.trim_end().to_owned()),
            _ => {}
        }
    }

    fn wrong(&mut self, ask: &Ask, wrong: Wrong) {
        eprintln!("{ask:?}: {}", wrong.text);
        match ask {
            // Docker did not even answer.
            _ if wrong.code.is_none() => {
                self.looking = false;
                let why = if self.stage == Stage::Starting { t("It does not start. Try with \"sudo systemctl start docker\", which says why.") } else { "" };
                if !matches!(self.stage, Stage::Stopped(_)) {
                    self.stage = Stage::Stopped(why.to_owned());
                }
                self.busy.clear();
            }
            Ask::Look => {
                self.looking = false;
                self.stage = Stage::Stopped(wrong.text);
            }
            // It may have been removed just now, and the list will say so.
            Ask::Inspect(_) | Ask::Load(_) | Ask::Watch => {}
            Ask::Logs(_) => self.logs = Some(wrong.text),
            _ => self.failed = Some(tf("Docker says: {}", &[&wrong.text])),
        }
    }

    fn happened(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Window(window::Event::Resized(size) | window::Event::Opened { size, .. }) => self.size = size,
            Event::Window(window::Event::Focused) => self.focused = true,
            Event::Window(window::Event::Unfocused) => self.focused = false,
            Event::Keyboard(keyboard::Event::KeyPressed { modified_key, modifiers, .. }) if !modifiers.control() && !modifiers.alt() && !modifiers.logo() => return self.key(&modified_key),
            _ => {}
        }
        Task::none()
    }

    fn key(&mut self, key: &keyboard::Key) -> Task<Message> {
        use keyboard::Key::{Character, Named as N};
        if self.question.is_some() {
            return match key.as_ref() {
                N(Named::Enter) | Character("y" | "s") => self.update(Message::Yes),
                N(Named::Escape) | Character("n" | "q") => self.update(Message::No),
                _ => Task::none(),
            };
        }
        if self.stage != Stage::Ready {
            return if key.as_ref() == N(Named::Enter) { self.update(Message::Again) } else { Task::none() };
        }
        match key.as_ref() {
            Character("j") | N(Named::ArrowDown) => return self.step(1),
            Character("k") | N(Named::ArrowUp) => return self.step(-1),
            Character("g") | N(Named::Home) => return self.step(isize::MIN),
            Character("G") | N(Named::End) => return self.step(isize::MAX),
            N(Named::PageDown) => return self.step(10),
            N(Named::PageUp) => return self.step(-10),
            N(Named::Tab) => return self.section_at(1),
            Character(n @ ("1" | "2" | "3" | "4" | "5")) => {
                let at = n.parse::<usize>().unwrap_or(1) - 1;
                return self.go(Section::ALL[at]);
            }
            Character("h") | N(Named::ArrowLeft | Named::Escape) if self.open => self.open = false,
            N(Named::Escape) => {
                self.failed = None;
                self.q.clear();
                self.settle();
            }
            Character("l") | N(Named::Enter | Named::ArrowRight) if !self.open => {
                if let Some(row @ Row::One(_)) = self.chosen.clone() {
                    return self.update(Message::Open(row));
                }
            }
            Character("/") if self.section != Section::Space => return operation::focus(SEARCH),
            Character("o") if self.open => {
                let tab = if self.tab == Tab::About { Tab::Logs } else { Tab::About };
                return self.update(Message::Tab(tab));
            }
            Character("o") => {
                if let Some(c) = self.container() {
                    let row = Row::One(c.id.clone());
                    self.tab = Tab::Logs;
                    return self.update(Message::Open(row));
                }
            }
            Character("s") => {
                let asks = self.start_or_stop();
                self.order(asks);
            }
            Character("r") => {
                let asks = self.meant().filter(|c| c.state.is_on()).map(|c| Ask::Restart(c.id.clone())).collect();
                self.order(asks);
            }
            Character("t") => {
                if let Some(c) = self.container().filter(|c| c.state.is_on()) {
                    return self.update(Message::Terminal(c.id.clone()));
                }
            }
            Character("d") | N(Named::Delete) => {
                self.question = self.remove();
                if self.question.is_none() && matches!(self.chosen, Some(Row::One(_))) {
                    let own = self.section == Section::Networks && self.world.networks.iter().any(|n| n.is_docker_s() && self.chosen == Some(Row::One(n.id.clone())));
                    self.failed = Some(if own { t("Docker needs this one.") } else { t("In use: remove the containers that use it first.") }.to_owned());
                }
            }
            _ => {}
        }
        Task::none()
    }

    fn section_at(&mut self, by: usize) -> Task<Message> {
        let at = Section::ALL.iter().position(|s| *s == self.section).unwrap_or(0);
        self.go(Section::ALL[(at + by) % Section::ALL.len()])
    }

    fn step(&mut self, by: isize) -> Task<Message> {
        let rows = self.rows();
        let Some(last) = rows.len().checked_sub(1) else { return Task::none() };
        let at = self.chosen.as_ref().and_then(|c| rows.iter().position(|r| r == c)).unwrap_or(0);
        let mut to = at.saturating_add_signed(by).min(last);
        // With the details in view, the keys go from one to another and skip the names.
        if self.open && matches!(rows[to], Row::Project(_)) {
            to = if by > 0 { (to + 1).min(last) } else { to.checked_sub(1).unwrap_or(at) };
        }
        self.choose(rows[to].clone());
        // It is always in view, with a little of what comes next.
        #[expect(clippy::cast_precision_loss, reason = "nobody has that many")]
        let top = to as f32 * (ROW + GAP);
        let (from, height) = self.at;
        let y = if top - ROW < from { (top - ROW).max(0.0) } else if top + 2.0 * ROW > from + height { top + 2.0 * ROW - height } else { return Task::none() };
        self.at.0 = y;
        operation::scroll_to(LIST, scrollable::AbsoluteOffset { x: None, y: Some(y) })
    }

    /// The chosen container, or all those of the chosen project.
    fn meant(&self) -> impl Iterator<Item = &Container> {
        let project = match &self.chosen {
            Some(Row::Project(p)) if self.section == Section::Containers => Some(p.as_str()),
            _ => None,
        };
        self.container().into_iter().chain(project.into_iter().flat_map(|p| self.world.of_project(p)))
    }

    fn start_or_stop(&self) -> Vec<Ask> {
        let all: Vec<_> = self.meant().collect();
        switch(&all)
    }

    /// What is asked before removing the chosen one. `None`: it cannot be.
    pub fn remove(&self) -> Option<Question> {
        let Some(Row::One(id)) = &self.chosen else { return None };
        let w = &self.world;
        let question = |kind, name: &str, text: String| Question { title: tf("Remove {}?", &[&name]), text, button: t("Remove"), asks: vec![Ask::Remove(kind, id.clone())] };
        match self.section {
            Section::Containers => {
                let c = self.container()?;
                let text = if c.state.is_on() { t("It is running, and it will be stopped first. What it wrote outside its volumes is lost.") } else { t("What it wrote outside its volumes is lost.") };
                Some(question(Kind::Container, &c.name, text.to_owned()))
            }
            Section::Images => {
                let i = w.images.iter().find(|i| i.id == *id).filter(|i| w.with_image(i).next().is_none())?;
                let name = i.names.first().map_or(docker::world::short(&i.id), String::as_str);
                let mut q = question(Kind::Image, name, t("It will have to be downloaded, or built, again.").to_owned());
                // With several names, Docker only lets go of it name by name.
                if !i.names.is_empty() {
                    q.asks = i.names.iter().map(|n| Ask::Remove(Kind::Image, n.clone())).collect();
                }
                Some(q)
            }
            Section::Volumes => {
                let v = w.volumes.iter().find(|v| v.name == *id).filter(|v| w.with_volume(&v.name).next().is_none())?;
                Some(question(Kind::Volume, &v.name, t("Everything it keeps is lost, and there is no way back.").to_owned()))
            }
            Section::Networks => {
                let n = w.networks.iter().find(|n| n.id == *id).filter(|n| !n.is_docker_s() && w.with_network(&n.name).next().is_none())?;
                Some(question(Kind::Network, &n.name, t("Docker Compose makes its own again when it needs them.").to_owned()))
            }
            Section::Space => None,
        }
    }
}

/// What a button of one or of several does: with any of them on, it stops them.
pub fn switch(all: &[&Container]) -> Vec<Ask> {
    let on: Vec<_> = all.iter().filter(|c| c.state.is_on()).collect();
    if on.is_empty() { all.iter().map(|c| Ask::Start(c.id.clone())).collect() } else { on.iter().map(|c| Ask::Stop(c.id.clone())).collect() }
}

/// What is thrown away at once, before doing it.
pub fn clean(world: &World, what: Option<Waste>) -> Question {
    let names = |all: Vec<&str>| all.join(", ");
    let (title, text, asks) = match what {
        Some(Waste::Containers) => (t("Remove the stopped containers?"), names(world.containers.iter().filter(|c| !c.state.is_on()).map(|c| c.name.as_str()).collect()), vec![Ask::Clean(Waste::Containers)]),
        Some(Waste::Images) => (t("Remove the images that no container uses?"), t("They will have to be downloaded, or built, again.").to_owned(), vec![Ask::Clean(Waste::Images)]),
        Some(Waste::Build) => (t("Empty the build cache?"), t("The next time, building takes longer.").to_owned(), vec![Ask::Clean(Waste::Build)]),
        // One by one, so that only those that were read here go.
        None => {
            let all: Vec<_> = world.volumes.iter().map(|v| v.name.as_str()).filter(|v| world.with_volume(v).next().is_none()).collect();
            let asks = all.iter().map(|v| Ask::Remove(Kind::Volume, (*v).to_owned())).collect();
            (t("Remove the volumes that no container uses?"), tf("Everything they keep is lost, and there is no way back: {}", &[&names(all)]), asks)
        }
    };
    Question { title: title.to_owned(), text, button: t("Remove"), asks }
}

/// What an order is about.
fn key(ask: &Ask) -> String {
    match ask {
        Ask::Start(id) | Ask::Stop(id) | Ask::Restart(id) | Ask::Remove(_, id) => id.clone(),
        other => format!("{other:?}"),
    }
}

pub fn cleaning(app: &App, what: Waste) -> bool {
    app.busy.contains(&key(&Ask::Clean(what)))
}

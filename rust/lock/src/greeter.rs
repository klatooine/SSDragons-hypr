//! The login screen. greetd starts it, before anyone has logged in, inside a
//! Hyprland that shows nothing else (see `hypr/greeter.lua`).

mod face;
mod greetd;
mod secret;

use std::{env, fs, os::unix::net::UnixStream, process::ExitCode, thread, time::Duration};

use drg_core::{Failure, Res, apply, i18n::t, paths::Paths};
use face::{Face, Gesture, Phase};
use iced::{Element, Event, Subscription, Task, event, keyboard, keyboard::key::Named, window};
use iced_layershell::{
    daemon,
    reexport::{Anchor, KeyboardInteractivity, Layer},
    settings::{LayerShellSettings, Settings, StartMode},
    to_layer_message,
};
use jiff::Zoned;

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
enum Message {
    Happened(Event),
    Tick,
    Reply(Result<bool, String>),
}

struct Greeter {
    face: Face,
    people: Vec<String>,
    command: Vec<String>,
}

/// The people who can log in, from the contents of /etc/passwd.
fn people(passwd: &str) -> Vec<String> {
    let person = |line: &str| {
        let f: Vec<&str> = line.split(':').collect();
        let [name, _, id, _, _, _, shell] = f[..] else { return None };
        let id: u32 = id.parse().ok()?;
        ((1000..60000).contains(&id) && !shell.ends_with("/nologin") && !shell.ends_with("/false")).then(|| name.to_owned())
    };
    passwd.lines().filter_map(person).collect()
}

fn prepare() -> Res<Greeter> {
    let command: Vec<String> = env::args().skip(1).collect();
    if command.is_empty() {
        return Err("usage: drg-greeter <command that starts the session>...".into());
    }
    let (_, theme, prefs) = apply::load(&Paths::from_env()?)?;
    let people = people(&fs::read_to_string("/etc/passwd").map_err(|e| Failure(format!("/etc/passwd: {e}")))?);
    let first = people.first().cloned().ok_or("There is nobody who can log in.")?;
    Ok(Greeter { face: Face::new(theme, prefs, first), people, command })
}

fn main() -> ExitCode {
    let state = match prepare() {
        Ok(g) => std::sync::Mutex::new(Some(g)),
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let boot_fn = move || state.lock().ok().and_then(|mut g| g.take()).expect("it only starts once");
    let done = daemon(boot_fn, || "drg-greeter".to_owned(), update, view)
        .subscription(|_| Subscription::batch([event::listen().map(Message::Happened), iced::time::every(Duration::from_secs(5)).map(|_| Message::Tick)]))
        .settings(Settings {
            fonts: shell::look::fonts(),
            antialiasing: true,
            layer_settings: LayerShellSettings {
                anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                layer: Layer::Overlay,
                exclusive_zone: -1,
                size: Some((0, 0)), // anchored on all four sides: the whole screen
                keyboard_interactivity: KeyboardInteractivity::Exclusive,
                start_mode: StartMode::AllScreens,
                ..Default::default()
            },
            ..Default::default()
        })
        .run();
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Cannot open the login screen: {e}");
            ExitCode::FAILURE
        }
    }
}

fn update(g: &mut Greeter, m: Message) -> Task<Message> {
    let c = &mut g.face;
    match m {
        // Tab goes to the next person, if there is more than one.
        Message::Happened(Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(Named::Tab), .. })) if c.phase != Phase::Checking => {
            let i = g.people.iter().position(|p| *p == c.user).unwrap_or(0);
            c.user.clone_from(&g.people[(i + 1) % g.people.len()]);
            c.secret.clear();
        }
        Message::Happened(e) => {
            if c.key(&e) == Gesture::Submit {
                c.phase = Phase::Checking;
                let (user, secret, command) = (c.user.clone(), c.secret.take(), g.command.clone());
                let (tx, rx) = iced::futures::channel::oneshot::channel();
                thread::spawn(move || {
                    let path = env::var_os("GREETD_SOCK").unwrap_or_default();
                    let r = UnixStream::connect(path).map_err(|e| Failure(format!("greetd: {e}"))).and_then(|s| greetd::log_in(s, &user, &secret, &command));
                    tx.send(r.map_err(|e| e.to_string()))
                });
                return Task::perform(rx, |r| Message::Reply(r.unwrap_or_else(|e| Err(e.to_string()))));
            }
        }
        Message::Tick => c.now = Zoned::now(),
        // greetd starts the session as soon as this one ends.
        Message::Reply(Ok(true)) => return iced::exit(),
        Message::Reply(Ok(false)) => (c.phase, c.says) = (Phase::Wrong, Some(t("That is not it").into())),
        Message::Reply(Err(e)) => {
            eprintln!("{e}");
            (c.phase, c.says) = (Phase::Wrong, Some(t("The session could not start").into()));
        }
        _ => {}
    }
    Task::none()
}

fn view(g: &Greeter, _: window::Id) -> Element<'_, Message> {
    g.face.view(None)
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_people() {
        let passwd = "root:x:0:0::/root:/bin/bash\ngreeter:x:965:965::/:/bin/bash\nana:x:1000:1000::/home/ana:/usr/bin/fish\nbackup:x:1001:1001::/:/usr/bin/nologin\nnobody:x:65534:65534::/:/usr/bin/nologin\n";
        assert_eq!(super::people(passwd), ["ana"]);
    }
}

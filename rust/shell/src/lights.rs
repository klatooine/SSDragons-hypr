//! The lights of the computer: they follow the theme, and go off when nobody looks.

use std::{
    env, fs,
    path::PathBuf,
    sync::{
        Mutex, PoisonError,
        mpsc::{Sender, channel},
    },
    thread,
    time::Duration,
};

use drg_core::{
    apply,
    lights::{self, Event, Lights, Part, Wish},
    paths::Paths,
};
use iced::futures::Stream;
use zbus::{blocking::Connection, zvariant::OwnedFd};

use crate::feeds::worker;

/// While OpenRGB starts, or if it stops.
const AGAIN: Duration = Duration::from_secs(5);
/// OpenRGB tells each thing that it finds: until it is quiet, it is still looking.
const QUIET: Duration = Duration::from_millis(1200);
/// To see that the lock is over.
const LOOK: Duration = Duration::from_millis(700);
/// What it takes for the last colors to get there, before sleeping.
const ARRIVE: Duration = Duration::from_millis(300);
/// Some devices take a while to be back after sleeping.
const BACK: Duration = Duration::from_secs(4);
const ASLEEP: Duration = Duration::from_secs(2);

/// What is seen in the settings.
#[derive(Debug, Clone, PartialEq)]
pub enum Now {
    /// OpenRGB is installed, and does not answer yet.
    Waiting,
    Here(Vec<Part>),
}

static TO: Mutex<Option<Sender<Event>>> = Mutex::new(None);

fn tell(e: Event) {
    if let Some(to) = &*TO.lock().unwrap_or_else(PoisonError::into_inner) {
        let _ = to.send(e);
    }
}

/// The theme or the settings may be others. What does not change is not sent again.
pub fn wish(w: Wish) {
    tell(Event::Wish(Box::new(w)));
}

pub fn locked() {
    tell(Event::Locked);
}

/// "drg lock" writes down which process it is, and it is there for as long as the lock.
fn is_locked() -> bool {
    let file = || {
        let session = env::var("WAYLAND_DISPLAY").ok()?.replace('/', "_");
        Some(PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?).join("drg").join(format!("lock-{session}")))
    };
    let pid: Option<u32> = file().and_then(|f| fs::read_to_string(f).ok()).and_then(|t| t.trim().parse().ok());
    pid.and_then(|p| fs::read_to_string(format!("/proc/{p}/comm")).ok()).is_some_and(|c| c.trim() == "drg")
}

/// The computer waits for the lights before sleeping or turning off, two seconds at most.
fn watch_sleep() -> zbus::Result<()> {
    const WHO: &str = "org.freedesktop.login1";
    let bus = Connection::system()?;
    let login = zbus::blocking::Proxy::new(&bus, WHO, "/org/freedesktop/login1", "org.freedesktop.login1.Manager")?;
    let hold = || login.call::<_, _, OwnedFd>("Inhibit", &("sleep:shutdown", "drg", "Turns the lights off", "delay")).ok();
    let mut held = hold();
    for signal in login.receive_all_signals()? {
        let what = signal.header().member().map(ToString::to_string);
        if !matches!(what.as_deref(), Some("PrepareForSleep" | "PrepareForShutdown")) {
            continue;
        }
        if signal.body().deserialize::<bool>()? {
            let (done, wait) = channel();
            tell(Event::Asleep(done));
            let _ = wait.recv_timeout(ASLEEP);
            drop(held.take());
        } else {
            tell(Event::Awake);
            held = hold();
        }
    }
    Ok(())
}

pub fn watch() -> impl Stream<Item = Option<Now>> {
    worker("lights", |emit| {
        // It may be installed later, and nobody is in a hurry.
        while !lights::is_installed() {
            thread::sleep(Duration::from_secs(30));
        }
        let Ok((_, theme, prefs)) = Paths::from_env().and_then(|p| apply::load(&p)) else { return };
        let mut wish = Wish::new(&prefs, &theme);
        let (to, mut inbox) = channel();
        *TO.lock().unwrap_or_else(PoisonError::into_inner) = Some(to.clone());
        thread::spawn(|| {
            if let Err(e) = watch_sleep() {
                eprintln!("The lights will not go off when the computer sleeps: {e}");
            }
        });
        if !emit(Some(Now::Waiting)) {
            return;
        }
        let (mut locked, mut asleep) = (is_locked(), false);
        loop {
            let mut l = match Lights::open(inbox, to.clone()) {
                Ok(l) => l,
                Err(back) => {
                    inbox = back;
                    // What is asked meanwhile is for when it answers.
                    match inbox.recv_timeout(AGAIN) {
                        Ok(Event::Wish(w)) => wish = *w,
                        Ok(Event::Locked) => locked = true,
                        Ok(Event::Asleep(_)) => asleep = true,
                        Ok(Event::Awake) => asleep = false,
                        _ => {}
                    }
                    continue;
                }
            };
            // `looking`: there is something new in the list. `back`: it has just woken up.
            let (mut looking, mut back, mut alive) = (false, false, true);
            let mut shown = None;
            while alive {
                alive = looking || l.show(&wish, wish.is_dark(locked, asleep)).is_some();
                if !looking && shown.as_ref() != Some(&l.parts) {
                    shown = Some(l.parts.clone());
                    if !emit(Some(Now::Here(l.parts.clone()))) {
                        return;
                    }
                }
                let wait = if looking { Some(QUIET) } else if back { Some(BACK) } else { locked.then_some(LOOK) };
                match l.wait(wait) {
                    Ok(Event::Wish(w)) => wish = *w,
                    Ok(Event::Locked) => locked = true,
                    Ok(Event::Asleep(done)) => {
                        asleep = true;
                        alive = l.show(&wish, wish.is_dark(locked, asleep)).is_some();
                        thread::sleep(ARRIVE);
                        let _ = done.send(());
                    }
                    Ok(Event::Awake) => {
                        (asleep, back) = (false, true);
                        l.forget();
                    }
                    Ok(e) if l.is_new_list(&e) => looking = true,
                    Ok(e) => alive &= !l.is_over(&e),
                    Err(_) if looking => {
                        looking = false;
                        alive = l.look().is_some();
                    }
                    Err(_) if back => {
                        back = false;
                        l.forget();
                    }
                    Err(_) => locked = is_locked(),
                }
            }
            inbox = l.into_inbox();
            if !emit(Some(Now::Waiting)) {
                return;
            }
            thread::sleep(Duration::from_secs(1));
        }
    })
}

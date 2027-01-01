//! Locks the session with the Wayland protocol made for it: while it is on, the
//! compositor shows nothing else, and if this program crashed the screen would
//! stay locked. It only opens when PAM says so.

mod face;
mod secret;

use std::{
    ffi::{OsStr, OsString},
    process::ExitCode,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use drg_core::{Failure, Res, apply, i18n::t, paths::Paths};
use face::{Face, Gesture, Phase};
use iced::{Element, Event, Subscription, Task, event, window};
use iced_sessionlock::{Settings, application, to_session_message};
use jiff::Zoned;
use nonstick::{AuthnFlags, ConversationAdapter, Transaction, TransactionBuilder};
use scenes::Material;
use shell::scene::{SceneView, Waking};
use zeroize::Zeroizing;

/// The PAM rule it uses. drg installs it; it is the one in `system-auth`.
const SERVICE: &str = "drg-lock";
/// Without typing for this long, the screensaver comes back.
const BACK_TO_SCENE: Duration = Duration::from_secs(60);

#[to_session_message]
#[derive(Debug, Clone)]
enum Message {
    Happened(Event),
    Tick,
    Reply(bool),
}

struct Dialogue(Zeroizing<String>);

impl ConversationAdapter for Dialogue {
    fn prompt(&self, _: impl AsRef<OsStr>) -> nonstick::Result<OsString> {
        Err(nonstick::ErrorCode::ConversationError)
    }

    fn masked_prompt(&self, _: impl AsRef<OsStr>) -> nonstick::Result<OsString> {
        Ok(OsString::from(self.0.as_str()))
    }

    fn error_msg(&self, _: impl AsRef<OsStr>) {}
    fn info_msg(&self, _: impl AsRef<OsStr>) {}
}

fn is_correct(user: &str, secret: Zeroizing<String>) -> bool {
    let attempt = || -> nonstick::Result<()> {
        let mut t = TransactionBuilder::new_with_service(SERVICE).username(user).build(Dialogue(secret).into_conversation())?;
        t.authenticate(AuthnFlags::empty())?;
        t.account_management(AuthnFlags::empty())
    };
    attempt().inspect_err(|e| eprintln!("PAM: {e}")).is_ok()
}

struct Lock {
    face: Face,
    /// Shown again when nobody types. `None`: this lock has no screensaver.
    scene: Option<Arc<Material>>,
    waking: Waking,
    touched: Instant,
}

impl Lock {
    fn cover(&mut self) {
        if let Some(m) = &self.scene {
            self.face.scene = Some(SceneView::shared(m.clone(), 1.4, false));
            self.waking = Waking::default();
        }
    }
}

fn prepare() -> Res<Lock> {
    let user = std::env::var("USER").map_err(|_| Failure::from("I do not know who you are: USER is not set."))?;
    let (_, theme, prefs) = apply::load(&Paths::from_env()?)?;
    let wants_scene = std::env::args().any(|a| a == "--screensaver");
    let scene = if wants_scene { Material::now(&theme, &prefs).inspect_err(|e| eprintln!("{e}")).ok().flatten() } else { None };
    let mut lock = Lock { face: Face::new(theme, prefs, user), scene: scene.map(Arc::new), waking: Waking::default(), touched: Instant::now() };
    lock.cover();
    Ok(lock)
}

fn main() -> ExitCode {
    let lock = match prepare() {
        Ok(c) => std::sync::Mutex::new(Some(c)),
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let boot_fn = move || (lock.lock().ok().and_then(|mut c| c.take()).expect("it only starts once"), Task::none());
    let done = application(boot_fn, update, view)
        .subscription(subscription)
        .settings(Settings { fonts: shell::look::fonts(), antialiasing: true, ..Settings::default() })
        .run();
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Cannot lock: {e}");
            ExitCode::FAILURE
        }
    }
}

fn subscription(l: &Lock) -> Subscription<Message> {
    // While the screensaver appears, a little more often: once it covers the rest, that is not drawn.
    let step = if l.face.scene.as_ref().is_some_and(|s| !s.covers()) { Duration::from_millis(500) } else { Duration::from_secs(5) };
    Subscription::batch([event::listen().map(Message::Happened), iced::time::every(step).map(|_| Message::Tick)])
}

fn update(l: &mut Lock, m: Message) -> Task<Message> {
    let c = &mut l.face;
    match m {
        Message::Happened(e) => {
            if let Some(scene) = &c.scene {
                if l.waking.by(&e, scene.seconds()) {
                    c.scene = None;
                    l.touched = Instant::now();
                }
                return Task::none();
            }
            let gesture = c.key(&e);
            if gesture != Gesture::Nothing || matches!(e, Event::Mouse(_)) {
                l.touched = Instant::now();
            }
            if gesture == Gesture::Submit {
                c.phase = Phase::Checking;
                let (user, secret) = (c.user.clone(), c.secret.take());
                // PAM waits a couple of seconds when it fails: in another thread.
                let (tx, rx) = iced::futures::channel::oneshot::channel();
                thread::spawn(move || tx.send(is_correct(&user, secret)));
                return Task::perform(rx, |r| Message::Reply(r.unwrap_or(false)));
            }
        }
        Message::Tick => {
            c.now = Zoned::now();
            if c.scene.is_none() && c.phase != Phase::Checking && l.touched.elapsed() > BACK_TO_SCENE {
                c.secret.clear();
                l.cover();
            }
        }
        Message::Reply(true) => return Task::done(Message::UnLock),
        Message::Reply(false) => (c.phase, c.says) = (Phase::Wrong, Some(t("That is not it").into())),
        Message::UnLock => {}
    }
    Task::none()
}

fn view(l: &Lock, _: window::Id) -> Element<'_, Message> {
    l.face.view(None)
}

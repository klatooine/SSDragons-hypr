//! What is drawn full screen: the screensaver and, with `--wallpaper`, the
//! wallpaper of the desktop. The screensaver closes with any key, click or
//! movement; it does not lock the computer, another program does that.

use std::{process::ExitCode, time::Duration};

use scenes::{Material, follows_picture};
use iced::{Element, Event, Length, Subscription, Task, event, widget::{Stack, shader}, window};
use iced_layershell::{
    daemon,
    reexport::{Anchor, KeyboardInteractivity, Layer},
    settings::{LayerShellSettings, Settings, StartMode},
    to_layer_message,
};
use shell::{scene::{SceneView, Waking}, feeds};
use drg_core::{Failure, Res, apply, game, settings::Prefs, wallpapers, paths::Paths, system, theme};

const FADE: f32 = 1.2;

struct SceneState {
    /// The last one is the one you see; the one before it is fading away.
    layers: Vec<SceneView>,
    waking: Waking,
    is_wallpaper: bool,
    current: String,
}

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
enum Message {
    Moment,
    Order,
    Happened(Event),
}

fn main() -> ExitCode {
    let arg = std::env::args().nth(1);
    let is_wallpaper = arg.as_deref() == Some("--wallpaper");
    let done = if is_wallpaper { wallpaper_state() } else { screensaver(arg) };
    match done.and_then(|e| open(e).map_err(|e| Failure(format!("Cannot open the scene: {e}")))) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// The theme in use or, to try it, the one you name: `drg-scene matrix`.
fn screensaver(id: Option<String>) -> Res<SceneState> {
    let paths = Paths::from_env()?;
    let prefs = Prefs::load(&paths)?;
    let id = id.unwrap_or_else(|| prefs.theme.clone());
    let (themes, _) = theme::all(&paths)?;
    let theme = themes.iter().find(|t| t.id == id).ok_or_else(|| Failure(format!("There is no theme called \"{id}\".")))?;
    let material = Material::now(theme, &prefs)?.ok_or_else(|| Failure(format!("Theme \"{id}\" has no animated scene.")))?;
    Ok(SceneState { layers: vec![SceneView::new(material, 1.4, false)], waking: Waking::default(), is_wallpaper: false, current: id })
}

fn wallpaper_state() -> Res<SceneState> {
    let (material, current) = current_wallpaper()?;
    Ok(SceneState { layers: vec![SceneView::new(material, 0.0, true)], waking: Waking::default(), is_wallpaper: true, current })
}

/// Which wallpaper to show, with a name to tell whether it changed.
fn current_wallpaper() -> Res<(Material, String)> {
    let paths = Paths::from_env()?;
    let (_, theme, a) = apply::load(&paths)?;
    // On battery, or while playing, the wallpaper stays still. The bar says when that changes.
    if a.animated_wallpaper && !game::is_on(&paths) && !system::on_battery() && let Some(m) = Material::now(&theme, &a)? {
        // The scene of a theme that follows the picture changes with it.
        let picture = if follows_picture(&theme) { a.wallpapers.get(&theme.id).cloned().unwrap_or_default() } else { String::new() };
        return Ok((m, format!("{} {picture}", theme.id)));
    }
    let f = wallpapers::current(&theme, &a).ok_or_else(|| Failure(format!("\"{}\" has no wallpapers.", theme.title)))?;
    Ok((Material::still(&f.path)?, f.path.to_string_lossy().into_owned()))
}

fn open(state: SceneState) -> Result<(), iced_layershell::Error> {
    let is_wallpaper = state.is_wallpaper;
    let first = std::sync::Mutex::new(Some(state));
    let boot_fn = move || first.lock().ok().and_then(|mut p| p.take()).expect("it only starts once");
    daemon(boot_fn, move || if is_wallpaper { "drg-wallpaper" } else { "drg-scene" }.to_owned(), update, view)
        .subscription(watch)
        .settings(Settings {
            layer_settings: LayerShellSettings {
                anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                layer: if is_wallpaper { Layer::Background } else { Layer::Overlay },
                exclusive_zone: -1,
                size: Some((0, 0)), // anchored on all four sides: the whole screen
                keyboard_interactivity: if is_wallpaper { KeyboardInteractivity::None } else { KeyboardInteractivity::Exclusive },
                events_transparent: is_wallpaper,
                start_mode: StartMode::AllScreens,
                ..Default::default()
            },
            ..Default::default()
        })
        .run()
}

fn watch(e: &SceneState) -> Subscription<Message> {
    let mut all = Vec::new();
    // The scenes move on their own; this only takes away the ones that are covered.
    if e.layers.len() > 1 {
        all.push(iced::time::every(Duration::from_millis(200)).map(|_| Message::Moment));
    }
    if e.is_wallpaper {
        all.push(Subscription::run(|| feeds::from_socket("wallpaper")).map(|_: String| Message::Order));
    } else {
        all.push(event::listen().map(Message::Happened));
    }
    Subscription::batch(all)
}

fn update(e: &mut SceneState, m: Message) -> Task<Message> {
    let event = match m {
        Message::Moment => {
            if e.layers.last().is_some_and(|v| v.seconds() > FADE + 0.1) && e.layers.len() > 1 {
                e.layers.drain(..e.layers.len() - 1);
            }
            return Task::none();
        }
        Message::Order => {
            match current_wallpaper() {
                Ok((material, current)) if current != e.current => {
                    e.layers.drain(..e.layers.len().saturating_sub(1));
                    e.layers.push(SceneView::new(material, FADE, true));
                    e.current = current;
                }
                Ok(_) => {}
                Err(e) => eprintln!("{e}"),
            }
            return Task::none();
        }
        Message::Happened(event) => event,
        _ => return Task::none(),
    };
    let seconds = e.layers.last().map_or(0.0, SceneView::seconds);
    let quit = e.waking.by(&event, seconds);
    if quit { iced::exit() } else { Task::none() }
}

fn view(e: &SceneState, _: window::Id) -> Element<'_, Message> {
    Stack::with_children(e.layers.iter().map(|v| shader(v).width(Length::Fill).height(Length::Fill).into())).width(Length::Fill).height(Length::Fill).into()
}

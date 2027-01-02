mod device;

use std::{
    env,
    fs::{self, File, TryLockError},
    io::Write,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    thread,
    time::Duration,
};

use drg_core::{
    Failure, Res,
    apply::{apply, load, run_quiet, tell},
    boot, bootimage::{self, Failed}, calc, camera, capture, equalizer::Equalizer, gallery, game, headset, hello, i18n, mail, mouse, night,
    mouse::Choice,
    paths::{self, Paths},
    settings::{self, Prefs},
    shortcuts::{self, Action, Keys},
    system::{CpuMeter, Sensor, Watts},
    theme::{self, Theme},
    wallpapers, weather, webapps,
};

const HELP: &str = "\
Look
  drg theme                       the themes there are
  drg theme <name>|next           change the theme
  drg theme gallery               the ones made by other people, already reviewed
  drg theme add <name>|<address>  installs one of them, or the one in that git repo
  drg theme remove <name>         takes it out
  drg theme update                brings them to the version reviewed last, as drg update does
  drg wallpaper                   the wallpapers of this theme
  drg wallpaper <file>|next       change the wallpaper
  drg wallpaper add <picture>...  add wallpapers to this theme
      --theme <name>                  ...to another theme
                                  they are the pictures in ~/Documents/wallpapers/<theme>
  drg wallpaper-every 15|30|off   minutes until the next one of the same theme
  drg transparency <0-40>         how much shows through
  drg blur on|off
  drg night-light on|off|toggle   warmer light
  drg night-light sun             the same, following the sun of your city
  drg night-light <2500-6000>     how warm, in kelvin
  drg equalizer                   the one in use, and the ones there are
  drg equalizer flat|natural|bass|rock|pop|voice|custom
                                  flat is the sound as it comes; custom, the one made in the sound panel
  drg language <en|es>
  drg keyboard <us|es|fr|...>
  drg mac-keys on|off             swaps the º and < keys of a Mac
  drg mouse-scroll inverted|normal
                                  inverted follows your finger, as on a phone
  drg mouse speed <0-100>         that of the pointer, for any mouse
  drg mouse acceleration|left-handed on|off
  drg mouse                       its DPI, polling rate and battery, if drg knows the model
  drg mouse dpi|rate <number>     changes them: the rate is in hertz
  drg mouse game <dpi> <hertz>|off
                                  others while game mode is on
  drg mouse default               leaves it as the profile kept in the mouse says
  drg headset                     how it is, if drg knows it or HeadsetControl is installed
  drg headset voice off|low|medium|high
                                  hearing your own voice
  drg headset off-after <minutes> 0 is never
  drg headset equalizer flat|bass|focus|smiley
                                  the one that is inside the headset
  drg lights                      the parts with lights (RGB), and what they shine with
  drg lights theme|off|#rrggbb [part]
                                  like the theme, off or a color, all of them or one part
  drg lights rest <part>          that part, like the rest
  drg lights brightness 5-100
  drg gesture                     what each swipe on the touchpad does
  drg gesture <which> <what>      changes it: drg gesture three_up apps
  drg shortcut                    the shortcuts that can be changed
  drg shortcut <name> <keys>      changes one: drg shortcut browser super+i
  drg shortcut <name> none|default
  drg shortcut app:<file> <keys>  one that opens an application, by its .desktop file
  drg launch <file>               opens that application
  drg camera on|off               the webcam; off, no program can open it
  drg weather <city>|auto|off     auto finds the city by the internet connection
Every boot
  drg boot-theme fixed|random
  drg boot-wallpaper fixed|random     always among those of the theme
  drg boot-image                  the picture of the boot screen
  drg boot-image <picture>|default
                                  changes it, with your password; it takes about a minute
Idle
  drg screensaver 5|10|15|show    minutes, or show it now
  drg lock-after 0|5|10           minutes after the screensaver; 0 is both at once
  drg lock                        lock now
Games
  drg game on|off|toggle          no effects, no notifications, full power
  drg play <command>...           the same, only while that game runs
                                  Steam launch options: drg play %command%
Other
  drg panel <name>                launcher, menu, workspaces, calendar, system, sound, settings, power,
                                  notices, music, clipboard, help or a page of the settings, such as
                                  themes, monitors, mouse or updates
  drg system                      processor, graphics, memory, disk and watts
  drg calc <sum>
  drg device                      the mice and headsets that drg knows, and which ones are here
  drg device report               writes the file of one that is missing. It only asks the mouse
  drg device try|forget <file>    uses that file on this computer, until it restarts
  drg app                         the web pages that are applications
  drg app add <name> <address>    makes one: drg app add Spotify open.spotify.com
  drg app open|remove <which>     removing it forgets its session
  drg hello                       the greeting of the terminal
  drg check                       check themes and settings
  drg update                      update everything: system, applications and drg
  drg firmware                    update the firmware, asking before each one
  drg undo                        go back to how the system was before an update
  drg capture copy|area|screen|window|annotate|text|record
                                  record again stops the recording
  drg apply                       apply everything again
  drg logout";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match run(&args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[&str]) -> Res<ExitCode> {
    match args {
        [] | ["help" | "-h" | "--help"] => println!("{HELP}"),
        ["watts-service"] => watts_service()?,
        ["play", command, rest @ ..] => return play(&Paths::from_env()?, command, rest),
        _ => with_paths(&Paths::from_env()?, args)?,
    }
    Ok(ExitCode::SUCCESS)
}

fn the_mouse(paths: &Paths) -> Res<(mouse::Model, mouse::Seen)> {
    let (model, seen) = mouse::look(paths).ok_or("There is no mouse here that drg can change. Those that it knows: \"drg device\". To add yours: \"drg device report\".")?;
    Ok((model, seen?))
}

fn without_game(paths: &Paths, model: &mouse::Model, seen: &mouse::Seen) -> Res<Choice> {
    Ok(mouse::without_game(&Prefs::load(paths)?, &model.id, seen, game::is_on(paths)).0)
}

/// First in the mouse: what it does not accept is not kept.
fn choose_mouse(paths: &Paths, model: &mouse::Model, choice: Option<Choice>) -> Res<()> {
    // During a game with its own values, this one waits until it ends.
    if !mouse::is_playing(&Prefs::load(paths)?, &model.id, game::is_on(paths)) {
        mouse::put(model, choice)?;
    }
    settings::set_mouse(paths, &model.id, false, choice)?;
    let _ = tell("shell", "reload");
    Ok(())
}

/// The closest to what was written that the mouse has.
fn to_choice(seen: &mouse::Seen, before: Choice, dpi: Option<&str>, rate: Option<&str>) -> Res<Choice> {
    let mut want = before;
    if let Some(n) = dpi {
        let n: u32 = n.parse().map_err(|_| Failure::from("The DPI is a number, such as 800."))?;
        want.dpi = seen.dpis.nearest(n.min(u16::MAX.into()) as u16).ok_or("This mouse does not say which DPI it has.")?;
    }
    if let Some(n) = rate {
        let found = seen.rates.iter().copied().find(|r| r.to_string() == n);
        want.rate = found.ok_or_else(|| Failure(format!("This mouse, as it is connected now, has: {}.", seen.rates.iter().map(u16::to_string).collect::<Vec<_>>().join(", "))))?;
    }
    Ok(want)
}

fn with_paths(paths: &Paths, args: &[&str]) -> Res<()> {
    let set = |key: &str, value: toml_edit::Value| settings::update(paths, &[key], value).and_then(|_| apply(paths));
    let minutes = |n: &str| n.parse::<i64>().map_err(|_| Failure::from("That has to be a number of minutes."));
    match args {
        ["system"] => system(&Prefs::load(paths)?),
        ["calc", rest @ ..] if !rest.is_empty() => {
            load(paths)?; // for the way the language writes numbers
            println!("{}", calc::solve(&rest.join(" "), i18n::decimal_comma()).ok_or("I cannot work that out.")?);
        }
        ["check"] => {
            i18n::load(paths, &Prefs::load(paths)?.language)?;
            let (themes, failures) = theme::all(paths)?;
            for t in &themes {
                println!("{:<12} {} wallpapers", t.id, wallpapers::of(t).len());
            }
            let failures: Vec<Failure> = failures.into_iter().chain(mouse::models(paths).1).chain(headset::models(paths).1).collect();
            if !failures.is_empty() {
                let list: Vec<String> = failures.iter().map(ToString::to_string).collect();
                return Err(Failure(list.join("\n")));
            }
        }
        ["device", rest @ ..] => device::run(paths, rest)?,
        // Each new terminal calls it.
        ["hello"] => hello::say(paths)?,
        ["apply"] => apply(paths)?,
        ["theme"] => {
            let (themes, current, _) = load(paths)?;
            for t in &themes {
                println!("{} {:<12} {}", if t.id == current.id { "*" } else { " " }, t.id, t.title);
            }
        }
        ["theme", "gallery"] => {
            let (all, failures) = gallery::all(paths);
            for e in &all {
                println!("{:<20} {} ({}, {})", e.id, e.about, e.author, e.license);
            }
            if all.is_empty() {
                println!("There are none yet.");
            }
            failures.iter().for_each(|f| eprintln!("{f}"));
        }
        // For the website and for whoever reviews them: gallery/README.md.
        ["theme", "gallery", "export", folder, only @ ..] => println!("{} themes", gallery::export(paths, Path::new(folder), only)?),
        ["theme", "add", what] => {
            let a = gallery::add(paths, what)?;
            println!("{} is installed. To use it: drg theme {}", a.title, a.id);
            if !a.reviewed {
                println!("It is not in the gallery: nobody has reviewed it. Its version is {}.", a.commit);
            }
            // Settings lists it and, if it was already in use, it shows.
            if Prefs::load(paths)?.theme == a.id {
                apply(paths)?;
            } else {
                let _ = tell("shell", "reload");
            }
        }
        ["theme", "remove", id] => {
            gallery::remove(paths, id)?;
            let _ = tell("shell", "reload");
        }
        ["theme", "update"] => {
            let told = gallery::update(paths)?;
            if !told.is_empty() {
                println!("{}", told.join("\n"));
                apply(paths)?;
            }
        }
        ["theme", "add" | "remove"] => return Err("Which theme?".into()),
        ["theme", which] => {
            let (themes, current, _) = load(paths)?;
            let new = if *which == "next" {
                let i = themes.iter().position(|t| t.id == current.id).unwrap_or(0);
                &themes[(i + 1) % themes.len()]
            } else {
                find(&themes, which)?
            };
            set("theme", new.id.as_str().into())?;
            println!("{}", new.title);
        }
        ["wallpaper"] => {
            let (_, t, a) = load(paths)?;
            let current = wallpapers::current(&t, &a);
            for w in wallpapers::of(&t) {
                println!("{} {}", if Some(&w) == current.as_ref() { "*" } else { " " }, w.file);
            }
        }
        ["wallpaper", "add", rest @ ..] => add(paths, rest)?,
        ["wallpaper", which] => {
            let (_, t, a) = load(paths)?;
            let w = if *which == "next" { wallpapers::next(&t, &a) } else { wallpapers::of(&t).into_iter().find(|w| w.file == *which) };
            let w = w.ok_or_else(|| Failure(format!("{} does not have that wallpaper.", t.title)))?;
            settings::update(paths, &["wallpapers", &t.id], w.file.as_str())?;
            apply(paths)?;
            println!("{}", w.file);
        }
        ["wallpaper-every", "off"] => set("wallpaper_every", 0.into())?,
        ["wallpaper-every", n] => set("wallpaper_every", minutes(n)?.into())?,
        ["transparency", n] => set("transparency", n.parse::<i64>().map_err(|_| Failure::from("Transparency is a number from 0 to 40."))?.into())?,
        ["blur", on @ ("on" | "off")] => set("blur", (*on == "on").into())?,
        ["mail-ready"] => mail::ready(paths)?,
        ["mail-style", on @ ("on" | "off")] => set("mail_style", (*on == "on").into())?,
        ["night-light", "toggle"] => {
            let prefs = Prefs::load(paths)?;
            if prefs.night_by_sun {
                night::toggle(paths, &prefs)?;
                night::put(night::now(paths, &prefs));
            } else {
                set("night_light", (!prefs.night_light).into())?;
            }
        }
        ["night-light", what @ ("on" | "off" | "sun")] => {
            night::forget(paths);
            settings::update(paths, &["night_by_sun"], *what == "sun")?;
            set("night_light", (*what == "on").into())?;
        }
        ["night-light", kelvin] => set("night_warmth", kelvin.parse::<i64>().map_err(|_| Failure::from("The warmth goes from 2500 to 6000."))?.into())?,
        ["equalizer"] => {
            let now = Prefs::load(paths)?.equalizer;
            for e in Equalizer::ALL {
                println!("{} {}", if e == now { "*" } else { " " }, e.id());
            }
        }
        ["equalizer", which] => {
            let all = Equalizer::ALL.map(Equalizer::id);
            if !all.contains(which) {
                return Err(Failure(format!("There is no equalizer \"{which}\". There are: {}.", all.join(", "))));
            }
            set("equalizer", (*which).into())?;
        }
        ["camera", on @ ("on" | "off")] => camera::switch(*on == "on")?,
        ["capture", what] => capture::run(paths, what)?,
        ["undo"] => {
            let e = Command::new("bash").arg(paths.repo.join("install.sh")).arg("--undo").exec();
            return Err(Failure(format!("Cannot open the installer: {e}")));
        }
        // The installer calls it.
        ["wallpaper-folders"] => {
            for t in theme::all(paths)?.0 {
                wallpapers::hand_out(&t)?;
                println!("{}", t.own.display());
            }
            let startup = bootimage::folder(paths);
            fs::create_dir_all(&startup).map_err(|e| Failure(format!("{}: {e}", startup.display())))?;
        }
        ["language", which] => {
            let all = i18n::all(paths);
            if !all.iter().any(|l| l == which) {
                return Err(Failure(format!("There is no \"{which}\". There are: {}.", all.join(", "))));
            }
            set("language", (*which).into())?;
        }
        ["keyboard", which] => set("keyboard", (*which).into())?,
        ["mac-keys", on @ ("on" | "off")] => set("swap_mac_keys", (*on == "on").into())?,
        ["mouse-scroll", way @ ("inverted" | "normal")] => set("invert_mouse_scroll", (*way == "inverted").into())?,
        ["mouse"] => {
            let (model, seen) = the_mouse(paths)?;
            println!("{}\n{} DPI\n{} Hz, of {}", model.name, seen.now.dpi, seen.now.rate, seen.rates.iter().map(u16::to_string).collect::<Vec<_>>().join(", "));
            if let Some(b) = mouse::battery() {
                println!("{}%{}", b.percent, if b.charging { ", charging" } else { "" });
            }
            println!("{}", if seen.by_itself { "As the profile kept in the mouse says." } else { "As chosen here." });
            if let Some(g) = Prefs::load(paths)?.game_mice.get(&model.id) {
                println!("In game mode: {} DPI, {} Hz", g.dpi, g.rate);
            }
        }
        ["mouse", "default"] => choose_mouse(paths, &the_mouse(paths)?.0, None)?,
        ["mouse", "dpi", n] => {
            let (model, seen) = the_mouse(paths)?;
            let want = to_choice(&seen, without_game(paths, &model, &seen)?, Some(n), None)?;
            choose_mouse(paths, &model, Some(want))?;
            println!("{} DPI", want.dpi);
        }
        ["mouse", "rate", n] => {
            let (model, seen) = the_mouse(paths)?;
            choose_mouse(paths, &model, Some(to_choice(&seen, without_game(paths, &model, &seen)?, None, Some(n))?))?;
        }
        ["mouse", "game", rest @ ..] if rest == ["off"] || rest.len() == 2 => {
            let (model, seen) = the_mouse(paths)?;
            let want = if let [dpi, rate] = rest { Some(to_choice(&seen, seen.now, Some(dpi), Some(rate))?) } else { None };
            let prefs = settings::set_mouse(paths, &model.id, true, want)?;
            if game::is_on(paths) {
                mouse::put(&model, mouse::wanted(&prefs, &model.id, true))?;
            }
            let _ = tell("shell", "reload");
        }
        ["mouse", "speed", n] => set("mouse_speed", n.parse::<u8>().ok().filter(|n| *n <= 100).map(i64::from).ok_or("The speed goes from 0 to 100.")?.into())?,
        ["mouse", "acceleration", on @ ("on" | "off")] => set("mouse_acceleration", (*on == "on").into())?,
        ["mouse", "left-handed", on @ ("on" | "off")] => set("left_handed", (*on == "on").into())?,
        ["lights", rest @ ..] => device::lights(paths, rest)?,
        ["headset", rest @ ..] => device::headset(paths, rest)?,
        ["gesture"] => {
            for (name, job) in Prefs::load(paths)?.gestures() {
                println!("{name:<12} {job}");
            }
            println!("\nThey can do: {}", settings::GESTURE_JOBS.join(", "));
        }
        ["gesture", which, job] => {
            settings::update(paths, &["gestures", which], *job)?;
            apply(paths)?;
        }
        ["shortcut"] => {
            let (mut all, prefs) = (shortcuts::all(paths)?, Prefs::load(paths)?);
            all.extend(shortcuts::of_apps(&prefs.shortcuts, |_| None));
            for a in all.iter().filter(|a| a.name.is_some()) {
                let keys = shortcuts::keys_of(a, &prefs.shortcuts).map_or_else(|| "none".to_owned(), |k| k.to_string());
                println!("{:<20} {keys:<24} {}", a.name.as_deref().unwrap_or_default(), a.what);
            }
        }
        ["shortcut", name, keys @ ..] if !keys.is_empty() => {
            let (mut all, prefs) = (shortcuts::all(paths)?, Prefs::load(paths)?);
            all.extend(shortcuts::of_apps(&prefs.shortcuts, |_| None));
            if let Some(file) = name.strip_prefix("app:").filter(|_| !prefs.shortcuts.contains_key(*name)) {
                all.push(Action::app(file, file));
            }
            let action = all.iter().find(|a| a.name.as_deref() == Some(*name)).ok_or_else(|| Failure(format!("There is no shortcut \"{name}\". \"drg shortcut\" lists them.")))?;
            let changes = if action.file().is_some() && matches!(keys, ["none" | "default"]) {
                vec![((*name).to_owned(), None)]
            } else if *keys == ["none"] {
                vec![((*name).to_owned(), Some(String::new()))]
            } else {
                let keys = if *keys == ["default"] { action.usual() } else { Keys::parse(&keys.join(" ")) }.ok_or(Keys::HOW)?;
                if let Some(other) = shortcuts::owner(&all, &prefs.shortcuts, &keys).filter(|o| o.name != action.name) {
                    return Err(Failure(format!("{keys} is taken: {}.", other.what)));
                }
                shortcuts::give(&all, &prefs.shortcuts, name, &keys)
            };
            settings::set_shortcuts(paths, &changes)?;
            apply(paths)?;
        }
        ["weather", which, rest @ ..] => {
            if *rest == ["--if-missing"] && Prefs::load(paths)?.place.is_some() {
                return Ok(());
            }
            i18n::load(paths, &Prefs::load(paths)?.language)?;
            let place = match *which {
                "off" => None,
                "auto" => Some(weather::locate()?),
                city => Some(weather::find(city)?.into_iter().next().ok_or_else(|| Failure(format!("There is no city called {city}.")))?.0),
            };
            settings::set_place(paths, place.as_ref())?;
            apply(paths)?;
            println!("{}", place.map_or("off".into(), |p| p.name));
        }
        ["update"] => {
            let e = Command::new("bash").arg(paths.repo.join("install.sh")).arg("--update").exec();
            return Err(Failure(format!("Cannot open the installer: {e}")));
        }
        ["firmware"] => {
            // As root it does not ask for the password once for each device.
            let s = Command::new("sudo").args(["fwupdmgr", "update"]).status().map_err(|e| Failure(format!("Cannot open fwupdmgr: {e}")))?;
            // So that the bar knows: system/drg.rules allows it.
            run_quiet("systemctl", &["--no-ask-password", "start", "drg-health.service"]);
            // 2: there was nothing to do.
            if !s.success() && s.code() != Some(2) {
                return Err("The firmware was not updated.".into());
            }
        }
        ["boot-theme", how @ ("fixed" | "random")] => set("boot_theme", (*how).into())?,
        ["boot-wallpaper", how @ ("fixed" | "random")] => set("boot_wallpaper", (*how).into())?,
        ["boot-image"] => println!("{}", bootimage::current().map_or("default".into(), |(_, p)| p.display().to_string())),
        ["boot-image", which] => {
            let picture = if *which == "default" { None } else { Some(bootimage::prepare(Path::new(which))?) };
            bootimage::set(picture.as_ref()).map_err(|e| {
                Failure::from(match e {
                    Failed::NotAllowed => "Nothing has changed: it needs the password of someone who can use sudo.",
                    Failed::NotInUse => "Nothing has changed: the boot screen of SSDragons-hypr is not in use. The installer sets it up.",
                    Failed::NoRoom => "Nothing has changed: there is no room left in the startup partition.",
                    Failed::Other => "The startup files could not be made, so the picture there was before is back.",
                })
            })?;
            println!("Ready for the next time the computer starts.");
        }
        ["screensaver", "show"] => {
            Command::new("drg-scene").spawn().map_err(|e| Failure(format!("Cannot open drg-scene: {e}")))?;
        }
        ["screensaver", n] => set("screensaver", minutes(n)?.into())?,
        ["lock-after", n] => set("lock_after", minutes(n)?.into())?,
        ["lock", rest @ ..] => lock(rest)?,
        ["logout"] => logout(),
        ["game", what @ ("on" | "off" | "toggle")] => {
            let on = if *what == "toggle" { !game::is_on(paths) } else { *what == "on" };
            game::set(paths, on)?;
            println!("{}", if on { "on" } else { "off" });
        }
        // Hyprland calls it when the session starts.
        ["boot"] => {
            game::forget(paths);
            boot::once(paths)?;
            apply(paths)?;
        }
        ["app"] => {
            for a in webapps::all(paths) {
                println!("{:<20} {:<20} {}", a.id, a.name, a.address);
            }
        }
        ["app", "add", name, address] => println!("{}", webapps::add(paths, name, address)?.id),
        ["app", "open", which] => webapps::open(paths, &webapps::find(paths, which)?)?,
        ["app", "remove", which] => webapps::remove(paths, &webapps::find(paths, which)?)?,
        ["panel", which] => tell("shell", which)?,
        // The shortcuts that open an application: the shell knows how.
        ["launch", file] => tell("shell", &format!("launch {file}"))?,
        ["install"] => {
            let e = Command::new("bash").arg(paths.repo.join("install.sh")).arg("--apps").exec();
            return Err(Failure(format!("Cannot open the installer: {e}")));
        }
        _ => return Err(Failure(format!("I do not know that command.\n\n{HELP}"))),
    }
    Ok(())
}

fn find<'a>(themes: &'a [Theme], id: &str) -> Res<&'a Theme> {
    themes.iter().find(|t| t.id == id).ok_or_else(|| {
        let all: Vec<&str> = themes.iter().map(|t| t.id.as_str()).collect();
        Failure(format!("There is no theme \"{id}\". There are: {}.", all.join(", ")))
    })
}

fn add(paths: &Paths, args: &[&str]) -> Res<()> {
    let (themes, current, _) = load(paths)?;
    let (mut t, mut pictures) = (&current, Vec::new());
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match *arg {
            "--theme" => t = find(&themes, rest.next().ok_or("Which theme?")?)?,
            path => pictures.push(Path::new(path)),
        }
    }
    if pictures.is_empty() {
        return Err("Which picture do you want to add?".into());
    }
    // The first one of a new folder must not hide those that came with the theme.
    wallpapers::hand_out(t)?;
    for picture in pictures {
        let w = wallpapers::add(picture, &t.own)?;
        println!("{} -> {}", w.file, t.title);
    }
    Ok(())
}

/// One lock at a time in each session: two at once could leave one that nobody sees.
/// `Ok(None)`: this session already has one.
fn turn_to_lock() -> std::io::Result<Option<File>> {
    let var = |name| env::var_os(name).ok_or_else(|| std::io::Error::other(format!("{name:?} is not set")));
    let session = var("WAYLAND_DISPLAY")?.to_string_lossy().replace('/', "_");
    let dir = PathBuf::from(var("XDG_RUNTIME_DIR")?).join("drg");
    fs::create_dir_all(&dir)?;
    // Without emptying it: it may be that of the lock in place.
    let mut file = File::options().write(true).create(true).truncate(false).open(dir.join(format!("lock-{session}")))?;
    match file.try_lock() {
        Ok(()) => {
            // For hypr/gestures.lua, to know that there is a lock.
            let _ = file.set_len(0).and_then(|()| write!(file, "{}", std::process::id()));
            Ok(Some(file))
        }
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// Locks with our screen. If it cannot, hyprlock does it, so that the computer is
/// never left open.
fn lock(args: &[&str]) -> Res<()> {
    let turn = match turn_to_lock() {
        Ok(None) => return Ok(()),
        Ok(turn) => turn,
        // Better two locks than none.
        Err(e) => {
            eprintln!("{e}");
            None
        }
    };
    // They get the file too, so that the turn lasts as long as they do even if this ends first.
    let hold = || turn.as_ref().and_then(|f| f.try_clone().ok()).map_or_else(Stdio::null, Stdio::from);
    // Its lights may go off.
    let _ = tell("shell", "locked");
    // Under the lock the screensaver would keep drawing for nobody.
    run_quiet("pkill", &["-xf", "drg-scene"]);
    if Command::new("drg-lock").args(args).stdin(hold()).status().is_ok_and(|s| s.success()) {
        return Ok(());
    }
    match Command::new("hyprlock").stdin(hold()).status() {
        Ok(s) if s.success() => Ok(()),
        _ => Err("Neither drg-lock nor hyprlock could lock the session.".into()),
    }
}

/// Asks the applications to close properly before leaving.
fn logout() {
    let nice = Command::new("hyprshutdown").stdin(Stdio::null()).status();
    if !nice.is_ok_and(|s| s.success()) {
        run_quiet("hyprctl", &["dispatch", "hl.dsp.exit()"]);
    }
}

/// Game mode for as long as the game runs. The shell in between ignores the signal
/// Steam sends to stop the game, so that game mode always gets turned off.
fn play(paths: &Paths, command: &str, args: &[&str]) -> Res<ExitCode> {
    let already = game::is_on(paths);
    if let Err(e) = game::set(paths, true) {
        eprintln!("{e}"); // the game matters more
    }
    let script = r#"trap : TERM INT HUP; "$@" & game=$!; while :; do wait "$game"; code=$?; kill -0 "$game" 2>/dev/null || break; done; [ "$DRG_KEEP" = 1 ] || drg game off >/dev/null; exit "$code""#;
    let e = Command::new("sh").args(["-c", script, "drg-play", command]).args(args).env("DRG_KEEP", if already { "1" } else { "0" }).exec();
    Err(Failure(format!("Cannot start {command}: {e}")))
}

fn system(a: &Prefs) {
    let mut s = Sensor::new(a.other_watts);
    s.read_now();
    thread::sleep(Duration::from_millis(1000));
    let m = s.read_now();
    let n = |v: Option<f32>, u: &str| v.map_or("-".into(), |v| format!("{v:.0}{u}"));
    let gb = |v: Option<u64>| v.map_or("-".into(), |v| format!("{:.1}", v as f64 / 1e9));
    println!("CPU  {} {}", n(m.cpu, "%"), n(m.cpu_temp, "°"));
    println!("GPU  {} {}", n(m.gpu, "%"), n(m.gpu_temp, "°"));
    println!("RAM  {} of {} GB", gb(m.ram_used), gb(m.ram_total));
    println!("SSD  {} of {} GB", gb(m.disk_used), gb(m.disk_total));
    match m.watts {
        Some(Watts::Real(w)) => println!("{w:.0} W"),
        Some(Watts::Estimated(w)) => println!("≈{w:.0} W"),
        None => println!("- W"),
    }
}

/// systemd runs it as root. It only publishes whole watts every two seconds: at
/// that resolution it is no use for spying on what the processor does.
fn watts_service() -> Res<()> {
    let output = Path::new("/run/drg/cpu-watts");
    let mut c = CpuMeter::new();
    loop {
        if let Some(w) = c.watts() {
            paths::write_file(output, &format!("{w:.0}\n"))?;
        }
        thread::sleep(Duration::from_secs(2));
    }
}

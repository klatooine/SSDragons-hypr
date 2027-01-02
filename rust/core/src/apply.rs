//! Puts in place whatever the settings say and tells whatever is open.

use std::{
    env, fs,
    io::Write,
    os::unix::net::UnixStream,
    path::PathBuf,
    process::{Command, Stdio},
    time::Duration,
};

use crate::{
    Failure, Res,
    settings::Prefs,
    equalizer, game, generate, gtk, i18n, mail, night, palette,
    paths::Paths,
    theme::{self, Theme},
    wallpapers,
};

/// Where the shell and the wallpaper listen. The folder is yours alone: nobody else gets in.
pub fn socket_path(who: &str) -> Res<PathBuf> {
    let base = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute()).ok_or("XDG_RUNTIME_DIR is not set.")?;
    Ok(base.join("drg").join(format!("{who}.sock")))
}

pub fn tell(who: &str, command: &str) -> Res<()> {
    let path = socket_path(who)?;
    let mut s = UnixStream::connect(&path).map_err(|_| Failure(format!("drg-{who} is not running.")))?;
    s.set_write_timeout(Some(Duration::from_secs(1))).and_then(|()| writeln!(s, "{command}")).map_err(|e| Failure(e.to_string()))
}

/// The themes, the one in use and the settings.
pub fn load(paths: &Paths) -> Res<(Vec<Theme>, Theme, Prefs)> {
    let a = Prefs::load(paths)?;
    if let Err(e) = i18n::load(paths, &a.language) {
        eprintln!("{e}"); // it stays in English
    }
    let (themes, failures) = theme::all(paths)?;
    for f in failures {
        eprintln!("{f}");
    }
    let current = themes.iter().find(|t| t.id == a.theme).or(themes.first()).cloned();
    let current = current.ok_or_else(|| Failure(format!("There are no themes in {}.", paths.themes().display())))?;
    let mut current = current;
    if current.from_wallpaper && let Some(w) = wallpapers::current(&current, &a) {
        // With a picture that does not open, the colors written in the theme stay.
        if let Err(e) = palette::paint(paths, &mut current, &w.path) {
            eprintln!("{e}");
        }
    }
    Ok((themes, current, a))
}

pub fn apply(paths: &Paths) -> Res<()> {
    let (_, t, a) = load(paths)?;
    generate::all(paths, &t, &a, wallpapers::current(&t, &a).as_ref(), game::is_on(paths))?;
    follow_at_login(paths);
    // The desktop goes on without this.
    if let Err(e) = gtk::apply(paths, &t, &a) {
        eprintln!("{e}");
    }
    let new_mail = mail::put(a.mail_style.then_some(&t)).unwrap_or_else(|e| {
        eprintln!("{e}");
        false
    });
    // Whatever is open is told; whatever is not will read it when it starts.
    if env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        run_quiet("hyprctl", &["-q", "reload"]);
        // Out of sight, it opens again with the new look. Not with the theme that changes with
        // each picture, which would do it every half an hour.
        if new_mail && !t.from_wallpaper {
            run_quiet("hyprctl", &["dispatch", "require('mail').again"]);
        }
    }
    night::put(night::now(paths, &a));
    if let Err(e) = equalizer::put(paths, &a) {
        eprintln!("{e}");
    }
    run_quiet("pkill", &["-USR1", "-x", "kitty"]);
    for who in ["shell", "wallpaper", "docker"] {
        let _ = tell(who, "reload");
    }
    Ok(())
}

/// Only the wallpaper changed: Hyprland and the terminals need not hear about it, unless
/// the colors come from the picture.
pub fn wallpaper(paths: &Paths) -> Res<()> {
    let (_, t, a) = load(paths)?;
    if t.from_wallpaper {
        return apply(paths);
    }
    generate::wallpaper(paths, wallpapers::current(&t, &a).as_ref())?;
    follow_at_login(paths);
    for who in ["shell", "wallpaper"] {
        let _ = tell(who, "reload");
    }
    Ok(())
}

/// The login screen looks like the desktop. The installer creates this file and gives it
/// to whoever installs; without it there is nothing to do.
fn follow_at_login(paths: &Paths) {
    let theirs = std::path::Path::new("/etc/drg/settings.toml");
    if paths.settings != theirs && theirs.is_file() && let Ok(text) = fs::read(&paths.settings) {
        let _ = fs::write(theirs, text);
    }
}

pub fn run_quiet(program: &str, args: &[&str]) {
    let _ = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

//! Thunderbird with the look of the theme: userChrome.css for its windows and
//! userContent.css for the letters. It only reads them when it starts.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use crate::{
    Res, apply, at,
    gtk::{MARK, radius},
    paths::{self, Paths},
    theme::Theme,
};

/// Its main window, as it calls it in xulstore.json.
const MAIN: &str = "chrome://messenger/content/messenger.xhtml";
const WINDOWS: &str = include_str!("mail.css");
const LETTERS: &str = include_str!("mail-letter.css");
/// Without this it does not look at those files. The policies of install.sh cannot set it.
const SWITCH: &str = "user_pref(\"toolkit.legacyUserProfileCustomizations.stylesheets\", true); // drg style";

/// The profiles that have been opened at least once.
fn profiles(home: &Path) -> Vec<PathBuf> {
    let dirs = [".thunderbird", ".config/thunderbird"].into_iter().filter_map(|d| fs::read_dir(home.join(d)).ok());
    dirs.flat_map(|d| d.flatten()).map(|e| e.path()).filter(|p| p.join("prefs.js").is_file()).collect()
}

fn names(t: &Theme) -> String {
    let c = &t.colors;
    let colors = [
        ("bar", c.bar),
        ("panel", c.panel),
        ("window", c.window),
        ("raised", c.raised),
        ("line", c.line),
        ("text", c.text),
        ("muted", c.muted),
        ("accent", c.accent),
        ("ink", c.ink),
    ];
    let colors = colors.map(|(name, color)| format!("  --drg-{name}: #{};\n", color.hex())).concat();
    let (ui, title) = (&t.fonts.ui, t.fonts.display.as_ref());
    let (display, size) = title.map_or((ui, 16), |d| (&d.name, d.size));
    format!(
        "{MARK}:root, :host {{\n{colors}  --drg-radius: {}px;\n  --drg-font: \"{ui}\", sans-serif;\n  --drg-display: \"{display}\", \"{ui}\", sans-serif;\n  --drg-title: {}px;\n}}\n\n",
        radius(t),
        size + 5,
    )
}

/// Whether Thunderbird has this profile open. Its lock names the computer and the process.
fn is_open(profile: &Path) -> bool {
    let lock = fs::read_link(profile.join("lock")).unwrap_or_default();
    let process = lock.to_string_lossy().rsplit_once('+').map(|(_, pid)| Path::new("/proc").join(pid));
    process.is_some_and(|p| p.is_dir())
}

/// The events beside the mail start closed. Once you open or close them yourself, Thunderbird
/// writes it down here and it is no longer ours. While it runs it would write over this.
fn close_events(profile: &Path) -> Res<()> {
    let file = profile.join("xulstore.json");
    let text = fs::read_to_string(&file).unwrap_or_else(|_| "{}".into());
    let Ok(mut all) = serde_json::from_str::<Value>(&text) else { return Ok(()) };
    let pane = all.as_object_mut().map(|all| all.entry(MAIN).or_insert_with(|| json!({})));
    let pane = pane.and_then(Value::as_object_mut).map(|w| w.entry("today-pane-panel").or_insert_with(|| json!({})));
    let Some(pane) = pane.and_then(Value::as_object_mut) else { return Ok(()) };
    if pane.contains_key("collapsedinmodes") || is_open(profile) {
        return Ok(());
    }
    pane.insert("collapsedinmodes".into(), "mail".into());
    paths::write_file(&file, &all.to_string())
}

/// Puts the look in one profile, or takes it away. Says whether anything changed.
fn put_in(profile: &Path, t: Option<&Theme>) -> Res<bool> {
    let files = [("userChrome.css", WINDOWS), ("userContent.css", LETTERS)].map(|(name, css)| (profile.join("chrome").join(name), css));
    // One written by the person stays as it is, and so does all the rest.
    let theirs = |f: &PathBuf| fs::symlink_metadata(f).is_ok() && !fs::read_to_string(f).is_ok_and(|old| old.starts_with(MARK));
    if files.iter().any(|(f, _)| theirs(f)) {
        return Ok(false);
    }
    let mut changed = false;
    for (file, css) in files {
        let old = fs::read_to_string(&file).ok();
        let new = t.map(|t| names(t) + css);
        if old == new {
            continue;
        }
        changed = true;
        match new {
            Some(new) => paths::write_file(&file, &new)?,
            None => at(&file, fs::remove_file(&file))?,
        }
    }
    let file = profile.join("user.js");
    let before = fs::read_to_string(&file).unwrap_or_default();
    let mut lines: Vec<&str> = before.lines().filter(|l| *l != SWITCH).collect();
    if t.is_some() {
        lines.push(SWITCH);
    }
    if !lines.iter().copied().eq(before.lines()) {
        at(&file, fs::write(&file, lines.iter().map(|l| format!("{l}\n")).collect::<String>()))?;
    }
    if t.is_some() {
        close_events(profile)?;
    }
    Ok(changed)
}

/// In every profile. Without a theme, Thunderbird goes back to its own look.
pub fn put(t: Option<&Theme>) -> Res<bool> {
    let Some(home) = env::var_os("HOME").map(PathBuf::from) else { return Ok(false) };
    profiles(&home).iter().try_fold(false, |any, p| Ok(put_in(p, t)? || any))
}

/// Just before it starts: what it would write over if it were open, and the new profiles.
pub fn ready(paths: &Paths) -> Res<()> {
    let (_, t, a) = apply::load(paths)?;
    put(a.mail_style.then_some(&t)).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme() -> Theme {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let text = fs::read_to_string(repo.join("themes/space/theme.toml")).unwrap();
        toml::from_str(&text).unwrap()
    }

    #[test]
    fn comes_and_goes_without_touching_the_rest() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(".thunderbird/a.default");
        fs::create_dir_all(&p).unwrap();
        assert!(profiles(d.path()).is_empty());
        fs::write(p.join("prefs.js"), "").unwrap();
        assert_eq!(profiles(d.path()), std::slice::from_ref(&p));

        let mine = "user_pref(\"mine\", 1);\nuser_pref(\"calendar.registry.x.cache.enabled\", true); // drg\n";
        fs::write(p.join("user.js"), mine).unwrap();
        let t = theme();
        assert!(put_in(&p, Some(&t)).unwrap());
        assert!(!put_in(&p, Some(&t)).unwrap(), "the same again is not a change");
        let css = fs::read_to_string(p.join("chrome/userChrome.css")).unwrap();
        assert!(css.starts_with(MARK) && css.contains(&format!("--drg-accent: #{};", t.colors.accent.hex())), "{css}");
        assert_eq!(fs::read_to_string(p.join("user.js")).unwrap(), format!("{mine}{SWITCH}\n"));

        assert!(put_in(&p, None).unwrap());
        assert!(!p.join("chrome/userChrome.css").exists() && !p.join("chrome/userContent.css").exists());
        assert_eq!(fs::read_to_string(p.join("user.js")).unwrap(), mine);
        assert!(!put_in(&p, None).unwrap());
    }

    #[test]
    fn the_events_start_closed_until_you_choose() {
        let d = tempfile::tempdir().unwrap();
        let (p, store) = (d.path(), d.path().join("xulstore.json"));
        let read = || serde_json::from_str::<Value>(&fs::read_to_string(&store).unwrap()).unwrap();
        fs::write(&store, json!({ MAIN: { "folderTree": { "mode": "all" } } }).to_string()).unwrap();

        std::os::unix::fs::symlink(format!("127.0.1.1:+{}", std::process::id()), p.join("lock")).unwrap();
        put_in(p, Some(&theme())).unwrap();
        assert!(read()[MAIN]["today-pane-panel"].is_null(), "not while it is open");

        fs::remove_file(p.join("lock")).unwrap();
        put_in(p, Some(&theme())).unwrap();
        assert_eq!(read()[MAIN], json!({ "folderTree": { "mode": "all" }, "today-pane-panel": { "collapsedinmodes": "mail" } }));

        let yours = json!({ MAIN: { "today-pane-panel": { "collapsedinmodes": "" } } });
        fs::write(&store, yours.to_string()).unwrap();
        put_in(p, Some(&theme())).unwrap();
        assert_eq!(read(), yours);
    }

    #[test]
    fn a_style_written_by_hand_stays() {
        let d = tempfile::tempdir().unwrap();
        let css = d.path().join("chrome/userChrome.css");
        fs::create_dir(d.path().join("chrome")).unwrap();
        fs::write(&css, "mine").unwrap();
        assert!(!put_in(d.path(), Some(&theme())).unwrap() && !put_in(d.path(), None).unwrap());
        assert_eq!(fs::read_to_string(&css).unwrap(), "mine");
        assert!(!d.path().join("user.js").exists() && !d.path().join("chrome/userContent.css").exists());
    }

    /// A name that nobody gives a value to would leave that piece without color.
    #[test]
    fn every_name_has_a_value() {
        let given = names(&theme()) + WINDOWS;
        for css in [WINDOWS, LETTERS] {
            for name in css.split("var(").skip(1).filter_map(|r| r.split(')').next()).filter(|n| n.starts_with("--drg-")) {
                assert!(given.contains(&format!("{name}:")), "{name}");
            }
        }
    }
}

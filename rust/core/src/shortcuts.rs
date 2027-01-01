//! The shortcuts of hypr/shortcuts.lua, and the keys that were chosen for them.

use std::{collections::BTreeMap, fmt, fs};

use crate::{Res, at, i18n::{t, tr}, paths::Paths};

/// The keys that a shortcut can end in, as they are read and as XKB names them, besides the
/// letters and F1 to F12. The numbers, the arrows, the comma, the period and Print are not
/// here because hypr/shortcuts.lua has them for itself.
const KEYS: [(&str, &str); 24] = [
    ("Space", "SPACE"),
    ("Enter", "Return"),
    ("Esc", "Escape"),
    ("Tab", "Tab"),
    ("Del", "Delete"),
    ("Backspace", "BackSpace"),
    ("Insert", "Insert"),
    ("Home", "Home"),
    ("End", "End"),
    ("PageUp", "Prior"),
    ("PageDown", "Next"),
    ("Ñ", "ntilde"),
    ("Ç", "ccedilla"),
    ("º", "masculine"),
    ("<", "less"),
    ("-", "minus"),
    ("=", "equal"),
    ("'", "apostrophe"),
    ("`", "grave"),
    (";", "semicolon"),
    ("/", "slash"),
    ("\\", "backslash"),
    ("[", "bracketleft"),
    ("]", "bracketright"),
];

/// Before the file of an application, `app:org.gimp.GIMP.desktop`, in the names of the
/// shortcuts that were added to open one.
const APP: &str = "app:";

/// What is pressed for a shortcut. It is written `Super + Ctrl + Alt + Shift + M`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keys {
    /// Super, Ctrl, Alt and Shift.
    held: [bool; 4],
    key: String,
}

const HELD: [&str; 4] = ["Super", "Ctrl", "Alt", "Shift"];

impl Keys {
    pub const HOW: &str = "They are such as Super + M or Ctrl + Alt + Del, always with Super or Alt. The numbers, the arrows, the comma, the period and Print are not for choosing.";

    /// `None`: that is not for a shortcut, or not for one that can be chosen.
    pub fn new(held: [bool; 4], key: &str) -> Option<Self> {
        let upper = key.to_uppercase();
        let is_function = upper.strip_prefix('F').is_some_and(|n| (1..=12).any(|f| n == f.to_string()));
        let key = if upper.len() == 1 && upper.as_bytes()[0].is_ascii_uppercase() || is_function {
            upper
        } else {
            KEYS.iter().find(|(name, _)| name.to_uppercase() == upper)?.0.to_owned()
        };
        let [logo, ctrl, alt, _] = held;
        // Ctrl + Alt + F1 and the like change to another console, whatever is chosen.
        ((logo || alt) && !(ctrl && alt && is_function)).then_some(Self { held, key })
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut held = [false; 4];
        let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let key = parts.pop()?;
        for p in parts {
            let n = HELD.iter().position(|h| h.eq_ignore_ascii_case(p))?;
            if std::mem::replace(&mut held[n], true) {
                return None;
            }
        }
        Self::new(held, key)
    }

    fn held(&self) -> impl Iterator<Item = &'static str> {
        HELD.into_iter().zip(self.held).filter(|(_, on)| *on).map(|(name, _)| name)
    }

    /// As hypr/shortcuts.lua writes them.
    pub fn hyprland(&self) -> String {
        let key = KEYS.iter().find(|(name, _)| *name == self.key).map_or(self.key.as_str(), |(_, xkb)| xkb);
        self.held().map(str::to_uppercase).chain([key.to_owned()]).collect::<Vec<_>>().join(" + ")
    }

    /// In the language of the desktop.
    pub fn shown(&self) -> String {
        let key = match self.key.as_str() {
            // By itself, "Space" is the theme.
            "Space" => t("Super + Space").trim_start_matches("Super + "),
            "Enter" => t("Enter"),
            "Del" => t("Del"),
            "Backspace" => t("Backspace"),
            "Home" => t("Home key"),
            "End" => t("End key"),
            "PageUp" => t("Page up"),
            "PageDown" => t("Page down"),
            k => k,
        };
        self.held().map(|h| if h == "Shift" { t("Shift") } else { h }).chain([key]).collect::<Vec<_>>().join(" + ")
    }
}

impl fmt::Display for Keys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.held().try_for_each(|h| write!(f, "{h} + "))?;
        f.write_str(&self.key)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub group: String,
    pub what: String,
    /// The usual ones, as they are read.
    keys: String,
    /// Its name in the settings, if it can be changed.
    pub name: Option<String>,
}

impl Action {
    /// The one that opens an application, by its `.desktop` file.
    pub fn app(file: &str, name: &str) -> Self {
        Self { group: "Applications".into(), what: name.to_owned(), keys: String::new(), name: Some(format!("{APP}{file}")) }
    }

    /// The file of the application that it opens.
    pub fn file(&self) -> Option<&str> {
        self.name.as_deref().and_then(file_of)
    }

    /// The keys it has if nobody says.
    pub fn usual(&self) -> Option<Keys> {
        self.name.as_ref().and_then(|_| Keys::parse(&self.keys))
    }

    /// The ones it has now, for the help. `None`: it was left without any.
    pub fn shown(&self, chosen: &BTreeMap<String, String>) -> Option<String> {
        if self.name.is_none() { Some(tr(&self.keys)) } else { keys_of(self, chosen).map(|k| k.shown()) }
    }
}

/// The file of the application that a shortcut opens, by the name of the shortcut.
pub fn file_of(name: &str) -> Option<&str> {
    name.strip_prefix(APP)
}

/// They carry their description as "Group|What it does|Keys|name".
pub fn read(lua: &str) -> Vec<Action> {
    let chunks = lua.lines().filter(|l| !l.trim_start().starts_with("--")).flat_map(|l| l.split('"'));
    chunks
        .filter_map(|chunk| {
            let parts: Vec<&str> = chunk.split('|').collect();
            let (group, what, keys, name) = match parts[..] {
                [group, what, keys] => (group, what, keys, None),
                [group, what, keys, name] => (group, what, keys, Some(name.to_owned())),
                _ => return None,
            };
            Some(Action { group: group.to_owned(), what: what.to_owned(), keys: keys.to_owned(), name })
        })
        .collect()
}

pub fn all(paths: &Paths) -> Res<Vec<Action>> {
    let file = paths.repo.join("hypr/shortcuts.lua");
    at(&file, fs::read_to_string(&file)).map(|t| read(&t))
}

/// The ones added for applications. `name_of` says how the one of a file is called; if it is
/// no longer installed, it goes by its file.
pub fn of_apps(chosen: &BTreeMap<String, String>, name_of: impl Fn(&str) -> Option<String>) -> Vec<Action> {
    let files = chosen.keys().filter_map(|n| n.strip_prefix(APP));
    files.map(|f| Action::app(f, &name_of(f).unwrap_or_else(|| f.trim_end_matches(".desktop").to_owned()))).collect()
}

/// The keys of an action that can be changed. What was chosen wins over the usual ones of
/// another, also of one that came in an update: hypr/shortcuts.lua does the same.
pub fn keys_of(action: &Action, chosen: &BTreeMap<String, String>) -> Option<Keys> {
    let name = action.name.as_ref()?;
    if let Some(own) = chosen.get(name) {
        return Keys::parse(own);
    }
    action.usual().filter(|u| !chosen.values().any(|k| Keys::parse(k).as_ref() == Some(u)))
}

/// Who has those keys now.
pub fn owner<'a>(all: &'a [Action], chosen: &BTreeMap<String, String>, keys: &Keys) -> Option<&'a Action> {
    all.iter().find(|a| keys_of(a, chosen).as_ref() == Some(keys))
}

/// What to save so that an action has those keys. Another that had chosen them goes back to
/// its usual ones; one that had them as usual is left without, until they are free again.
pub fn give(all: &[Action], chosen: &BTreeMap<String, String>, name: &str, keys: &Keys) -> Vec<(String, Option<String>)> {
    let is_usual = all.iter().any(|a| a.name.as_deref() == Some(name) && a.usual().as_ref() == Some(keys));
    let others = chosen.iter().filter(|(n, k)| *n != name && Keys::parse(k).as_ref() == Some(keys)).map(|(n, _)| (n.clone(), None));
    others.chain([(name.to_owned(), (!is_usual).then(|| keys.to_string()))]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LUA: &str = include_str!("../../../hypr/shortcuts.lua");

    fn named<'a>(all: &'a [Action], name: &str) -> &'a Action {
        all.iter().find(|a| a.name.as_deref() == Some(name)).unwrap()
    }

    fn save(chosen: &BTreeMap<String, String>, changes: Vec<(String, Option<String>)>) -> BTreeMap<String, String> {
        let mut chosen = chosen.clone();
        for (name, keys) in changes {
            match keys {
                Some(k) => chosen.insert(name, k),
                None => chosen.remove(&name),
            };
        }
        chosen
    }

    #[test]
    fn keys_are_read_and_written() {
        let k = |s| Keys::parse(s).map(|k| (k.to_string(), k.hyprland()));
        let is = |read: &str, hyprland: &str| Some((read.to_owned(), hyprland.to_owned()));
        assert_eq!(k("shift+super + m"), is("Super + Shift + M", "SUPER + SHIFT + M"));
        assert_eq!(k("Ctrl + Alt + Del"), is("Ctrl + Alt + Del", "CTRL + ALT + Delete"));
        assert_eq!(k("Super + ñ"), is("Super + Ñ", "SUPER + ntilde"));
        assert_eq!(k("Alt + F12"), is("Alt + F12", "ALT + F12"));
        for bad in ["", "M", "Super", "Ctrl + C", "Shift + M", "Super + 1", "Super + left", "Super + ,", "Super + F13", "Super + F0", "Super + Super + M", "Super + M + N", "Ctrl + Alt + F2", "Super + \"", "Super + + "] {
            assert_eq!(k(bad), None, "{bad}");
        }
    }

    /// The names are in people's settings, and both ways of writing the keys say the same.
    #[test]
    fn the_ones_of_hyprland_agree() {
        let all = read(LUA);
        let mut names: Vec<_> = all.iter().filter_map(|a| a.name.as_deref()).collect();
        assert!(names.len() > 35, "{}", names.len());
        let code = LUA.split_once("-- ── Move around").unwrap().1.replace(",\n", ", ");
        for a in all.iter().filter(|a| a.name.is_some()) {
            let keys = a.usual().unwrap_or_else(|| panic!("{}: {}", a.what, a.keys));
            assert_eq!(keys.to_string(), a.keys);
            let line = code.split("bind(\"").find(|l| l.contains(&format!("|{}|{}|", a.what, a.keys))).unwrap();
            assert_eq!(line.split('"').next().unwrap(), keys.hyprland(), "{}", a.what);
            assert_eq!(owner(&all, &BTreeMap::new(), &keys), Some(a), "twice: {keys}");
        }
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all.iter().filter(|a| a.name.is_some()).count());
    }

    #[test]
    fn what_was_chosen_wins() {
        let all = read(LUA);
        let chosen = BTreeMap::new();
        let now = |chosen: &BTreeMap<String, String>, name: &str| keys_of(named(&all, name), chosen).map(|k| k.to_string());
        let (files, browser) = (Keys::parse("Super + F").unwrap(), Keys::parse("Super + B").unwrap());
        let chosen = save(&chosen, give(&all, &chosen, "browser", &files));
        assert_eq!((now(&chosen, "browser"), now(&chosen, "files")), (Some("Super + F".into()), None));
        // Those of the browser are free now, and the files take them.
        assert_eq!(owner(&all, &chosen, &browser), None);
        let chosen = save(&chosen, give(&all, &chosen, "files", &browser));
        assert_eq!(now(&chosen, "files"), Some("Super + B".into()));
        // Back to the usual ones: both, and nothing is left in the settings.
        let chosen = save(&chosen, give(&all, &chosen, "browser", &browser));
        assert_eq!((now(&chosen, "browser"), now(&chosen, "files"), chosen.len()), (Some("Super + B".into()), Some("Super + F".into()), 0));
        // None, and one that an update dropped.
        let chosen = save(&chosen, vec![("mail".into(), Some(String::new())), ("gone".into(), Some("Super + D".into()))]);
        assert_eq!((now(&chosen, "mail"), now(&chosen, "discord")), (None, None));
    }

    #[test]
    fn applications_have_them_too() {
        let (file, keys) = ("org.gimp.GIMP.desktop", Keys::parse("Super + F").unwrap());
        let chosen = save(&BTreeMap::new(), give(&read(LUA), &BTreeMap::new(), "app:org.gimp.GIMP.desktop", &keys));
        let apps = of_apps(&chosen, |f| (f == file).then(|| "GIMP".to_owned()));
        assert_eq!((apps.len(), apps[0].what.as_str(), apps[0].file()), (1, "GIMP", Some(file)));
        let all = [read(LUA), apps].concat();
        assert_eq!(owner(&all, &chosen, &keys).unwrap().what, "GIMP");
        // Another takes them, and nothing is left of it.
        let chosen = save(&chosen, give(&all, &chosen, "files", &keys));
        assert!(chosen.is_empty(), "{chosen:?}");
        assert_eq!(of_apps(&BTreeMap::from([("app:gone.desktop".into(), "Super + I".into())]), |_| None)[0].what, "gone");
    }
}

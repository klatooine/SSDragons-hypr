//! The installed applications, read from their .desktop files.

use std::{
    collections::HashSet,
    env, fs,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use drg_core::{Failure, Res, i18n};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// The name of its `.desktop` file.
    pub file: String,
    pub name: String,
    command: Vec<String>,
    in_terminal: bool,
    keywords: String,
    /// How its windows call themselves, if it says so. In lowercase.
    class: String,
    /// The file with its drawing, if there is one.
    pub icon: Option<PathBuf>,
}

/// Lowercase and without accents, so that "musica" finds "Música".
pub fn plain_text(s: &str) -> String {
    s.to_lowercase()
        .chars()
        // Files that come from a Mac have the accents apart from their letters.
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// Splits the Exec line as the standard says, without going through any shell.
fn split_exec(line: &str) -> Option<Vec<String>> {
    let (mut v, mut current, mut hay, mut quoted) = (Vec::new(), String::new(), false, false);
    let mut cs = line.chars();
    while let Some(c) = cs.next() {
        match c {
            '"' => (quoted, hay) = (!quoted, true),
            '\\' if quoted => current.push(cs.next()?),
            ' ' | '\t' if !quoted => {
                if hay {
                    v.push(std::mem::take(&mut current));
                }
                hay = false;
            }
            // %f, %U and the like: here it opens without files.
            // %u, %F... are the files to open: there are none.
            '%' => {
                if cs.next()? == '%' {
                    (hay, _) = (true, current.push('%'));
                }
            }
            c => (hay, _) = (true, current.push(c)),
        }
    }
    if hay {
        v.push(current);
    }
    (!quoted && !v.is_empty()).then_some(v)
}

fn parse(file: &str, text: &str, language: &str) -> Option<App> {
    let own = |key: &str| format!("{key}[{language}]");
    let (own_name, own_generic, own_keywords) = (own("Name"), own("GenericName"), own("Keywords"));
    let (mut name, mut local_name) = ("", "");
    let (mut icon, mut class) = ("", "");
    let (mut command, mut in_terminal, mut words) = (None, false, Vec::new());
    let mut inside = false;
    for line in text.lines() {
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| inside) else { continue };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "Type" if value != "Application" => return None,
            "NoDisplay" | "Hidden" if value == "true" => return None,
            "Name" => name = value,
            "Icon" => icon = value,
            "StartupWMClass" => class = value,
            "Exec" => command = split_exec(value),
            "Terminal" => in_terminal = value == "true",
            "OnlyShowIn" if !value.split(';').any(|e| e == "Hyprland") => return None,
            _ if key == own_name => local_name = value,
            _ => {}
        }
        if ["Name", "GenericName", "Keywords", &own_name, &own_generic, &own_keywords].contains(&key) {
            words.push(value);
        }
    }
    let name = if local_name.is_empty() { name } else { local_name }.to_owned();
    (!name.is_empty()).then_some(App { file: file.to_owned(), keywords: plain_text(&words.join(" ")), name, command: command?, in_terminal, class: class.to_lowercase(), icon: find_icon(icon) })
}

/// Papirus first, so that they all look alike; then whatever the app brings.
fn find_icon(name: &str) -> Option<PathBuf> {
    let valid = |r: &PathBuf| fs::metadata(r).is_ok_and(|m| m.is_file() && m.len() < 2 << 20);
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(valid);
    }
    if name.is_empty() || name.contains('/') {
        return None;
    }
    let home = env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join(".local/share/icons/hicolor");
    let system = Path::new("/usr/share/icons");
    let papirus = system.join("Papirus-Dark/64x64/apps");
    let own = [home, system.join("hicolor")].into_iter().flat_map(|b| ["scalable", "128x128", "256x256", "64x64", "48x48", "512x512", "32x32"].map(|s| b.join(s).join("apps")));
    std::iter::once(papirus)
        .chain(own)
        .chain([system.join("Adwaita/scalable/apps"), PathBuf::from("/usr/share/pixmaps")])
        .flat_map(|d| ["svg", "png"].map(|e| d.join(format!("{name}.{e}"))))
        .find(valid)
}

fn dirs() -> Vec<PathBuf> {
    let home = env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let data = env::var_os("XDG_DATA_HOME").map_or_else(|| home.join(".local/share"), PathBuf::from);
    let rest = env::var("XDG_DATA_DIRS").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    std::iter::once(data).chain(rest.split(':').map(PathBuf::from)).map(|d| d.join("applications")).collect()
}

pub fn all() -> Vec<App> {
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    let language = i18n::language();
    for dir in dirs() {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            // An app of yours with the same file name replaces the system one.
            if e.path().extension().is_some_and(|x| x == "desktop") && seen.insert(e.file_name()) {
                apps.extend(fs::read_to_string(e.path()).ok().and_then(|t| parse(&e.file_name().to_string_lossy(), &t, &language)));
            }
        }
    }
    apps.sort_by_cached_key(|a: &App| plain_text(&a.name));
    apps.dedup_by(|a, b| a.name == b.name && a.command == b.command);
    apps
}

/// The ones that match, best first. `uses` says how often each one was opened.
pub fn find<'a>(apps: &'a [App], q: &str, uses: impl Fn(&str) -> u32) -> Vec<&'a App> {
    let q = plain_text(q.trim());
    let mut v: Vec<(u8, u32, &App)> = apps
        .iter()
        .filter_map(|a| {
            let n = plain_text(&a.name);
            let score = if q.is_empty() || n.starts_with(&q) {
                0
            } else if n.split([' ', '-']).any(|p| p.starts_with(&q)) {
                1
            } else if n.contains(&q) {
                2
            } else if a.keywords.contains(&q) {
                3
            } else {
                return None;
            };
            Some((score, uses(&a.name), a))
        })
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    v.into_iter().map(|(_, _, a)| a).collect()
}

/// Starts a program and leaves it on its own.
pub fn start(command: &[&str]) -> Res<()> {
    let child = Command::new(command[0])
        .args(&command[1..])
        .current_dir(env::var_os("HOME").as_deref().map_or(Path::new("/"), Path::new))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // In its own group: if the shell closes, the app stays.
        .process_group(0)
        .spawn();
    let mut child = child.map_err(|e| Failure(format!("Cannot open {}: {e}", command[0])))?;
    // Someone has to collect it when it ends, or it would stay as a zombie.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// The application of a window.
pub fn of_window<'a>(apps: &'a [App], class: &str) -> Option<&'a App> {
    let class = class.to_lowercase();
    if class.is_empty() {
        return None;
    }
    let by_file = |a: &&App| a.file.to_lowercase().trim_end_matches(".desktop") == class;
    let by_program = |a: &&App| a.command.first().and_then(|c| c.rsplit('/').next()).is_some_and(|c| c.to_lowercase() == class);
    apps.iter().find(|a| a.class == class).or_else(|| apps.iter().find(by_file)).or_else(|| apps.iter().find(by_program))
}

impl App {
    fn start(&self, file: Option<&str>) -> Res<()> {
        let terminal: &[&str] = if self.in_terminal { &["kitty", "--"] } else { &[] };
        let command: Vec<&str> = terminal.iter().copied().chain(self.command.iter().map(String::as_str)).chain(file).collect();
        start(&command)
    }

    pub fn open(&self) -> Res<()> {
        self.start(None)
    }

    pub fn open_file(&self, path: &str) -> Res<()> {
        self.start(Some(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitting_exec() {
        let v = |s: &str| split_exec(s).unwrap_or_default();
        assert_eq!(v("firefox %u"), ["firefox"]);
        assert_eq!(v(r#""/opt/My App/app" --mode "a \"b\"" %F"#), ["/opt/My App/app", "--mode", "a \"b\""]);
        assert_eq!(v("app 100%% ''"), ["app", "100%", "''"]);
        assert!(split_exec("\"unclosed").is_none() && split_exec("").is_none());
    }

    #[test]
    fn entries() {
        let music = "[Desktop Entry]\nType=Application\nName=Music\nName[es]=Música\nExec=radio %U\nKeywords[es]=lofi;canción;\n[Desktop Action x]\nName=Other\nExec=other\n";
        assert_eq!(parse("m.desktop", music, "en").unwrap().name, "Music");
        let a = parse("m.desktop", music, "es").unwrap();
        assert_eq!((a.name.as_str(), a.command.as_slice()), ("Música", ["radio".to_owned()].as_slice()));
        assert!(parse("m.desktop", "[Desktop Entry]\nName=X\nExec=x\nNoDisplay=true\n", "en").is_none());
        assert!(parse("m.desktop", "[Desktop Entry]\nName=X\nExec=x\nOnlyShowIn=KDE;\n", "en").is_none());
        let other = parse("m.desktop", "[Desktop Entry]\nName=Muelle\nExec=m\n", "es").unwrap();
        let apps = [a, other];
        let names = |q: &str| find(&apps, q, |n| u32::from(n == "Muelle")).iter().map(|a| a.name.clone()).collect::<Vec<_>>();
        assert_eq!(names("musi"), ["Música"]);
        assert_eq!(names("cancion"), ["Música"]);
        assert_eq!(names("mu"), ["Muelle", "Música"]);
        assert!(names("zzz").is_empty());
    }

    #[test]
    fn whose_window() {
        let app = |file: &str, rest: &str| parse(file, &format!("[Desktop Entry]\nName={file}\n{rest}\n"), "en").unwrap();
        let apps = [app("org.x.Files.desktop", "Exec=/usr/bin/files"), app("mail.desktop", "Exec=run mail\nStartupWMClass=Org.X.Mail"), app("b.desktop", "Exec=/opt/Browser --new %u")];
        let of = |class: &str| of_window(&apps, class).map(|a| a.file.as_str());
        assert_eq!((of("org.x.files"), of("org.x.mail"), of("browser")), (Some("org.x.Files.desktop"), Some("mail.desktop"), Some("b.desktop")));
        assert_eq!((of("other"), of("")), (None, None));
    }
}

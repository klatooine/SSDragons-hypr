//! Web pages as applications: each one opens in a Firefox of its own, with nothing of a browser
//! around it. What there is to know about each is in its `.desktop` file, outside the repo, so
//! that updates leave them alone.

use std::{
    fs,
    io::ErrorKind,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use serde_json::Value;

use crate::{Failure, Res, at, paths::{self, Paths}};

const PREFIX: &str = "drg-app-";
const ADDRESS: &str = "X-drg-Address=";
const STYLE: &str = include_str!("../../../system/web-app.css");
const PREFS: &str = include_str!("../../../system/web-app.js");
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const PAPIRUS: &str = "/usr/share/icons/Papirus-Dark/64x64/apps";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebApp {
    /// `apple-music`: for the files, the window and the commands.
    pub id: String,
    pub name: String,
    pub address: String,
}

#[derive(Debug)]
pub enum Failed {
    BadName,
    BadAddress,
    /// There is one with that name.
    Taken,
    /// It is open, and its session cannot be deleted under it.
    Open,
    Other(Failure),
}

impl From<Failure> for Failed {
    fn from(f: Failure) -> Self {
        Self::Other(f)
    }
}

impl From<Failed> for Failure {
    fn from(f: Failed) -> Self {
        match f {
            Failed::BadName => "That name will not do.".into(),
            Failed::BadAddress => "That is not the address of a web page.".into(),
            Failed::Taken => "There is already one with that name.".into(),
            Failed::Open => "It is open. Close it first.".into(),
            Failed::Other(f) => f,
        }
    }
}

impl WebApp {
    /// What Hyprland calls its windows.
    pub fn class(&self) -> String {
        format!("{PREFIX}{}", self.id)
    }

    fn entry(&self, paths: &Paths) -> PathBuf {
        paths.data.join("applications").join(format!("{}.desktop", self.class()))
    }

    /// Its session and its icon.
    fn home(&self, paths: &Paths) -> PathBuf {
        paths.data.join("drg/web-apps").join(&self.id)
    }

    fn profile(&self, paths: &Paths) -> PathBuf {
        self.home(paths).join("profile")
    }
}

/// `Apple Music` is `apple-music`.
fn id_of(name: &str) -> String {
    let low = name.to_lowercase();
    let plain = low.chars().map(|c| match c {
        'á' | 'à' | 'ä' | 'â' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        c if c.is_ascii_alphanumeric() => c,
        _ => ' ',
    });
    plain.collect::<String>().split_whitespace().collect::<Vec<_>>().join("-")
}

/// As it was typed, `music.apple.com`, to a whole address. Nothing but web pages.
fn address_of(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let whole = match typed.split_once("://") {
        Some((scheme, rest)) => format!("{}://{rest}", scheme.to_ascii_lowercase()),
        None => format!("https://{typed}"),
    };
    let rest = whole.strip_prefix("https://").or_else(|| whole.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    let (name, port) = host.rsplit_once(':').unwrap_or((host, "1"));
    let good = !name.is_empty() && !name.starts_with(['.', '-']) && !name.contains("..") && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-')) && port.parse::<u16>().is_ok();
    // These would mean something else in the .desktop file.
    let safe = whole.len() <= 2000 && !whole.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\\' | '`' | '<' | '>'));
    (good && safe).then_some(whole)
}

pub fn all(paths: &Paths) -> Vec<WebApp> {
    let mut all: Vec<WebApp> = fs::read_dir(paths.data.join("applications")).into_iter().flatten().flatten().filter_map(|e| read(&e.path())).collect();
    all.sort_by_cached_key(|a| a.name.to_lowercase());
    all
}

fn read(entry: &Path) -> Option<WebApp> {
    let id = entry.file_name()?.to_str()?.strip_prefix(PREFIX)?.strip_suffix(".desktop")?.to_owned();
    // It is going to be the name of a folder.
    if id.is_empty() || id_of(&id) != id {
        return None;
    }
    let text = fs::read_to_string(entry).ok()?;
    let get = |key: &str| text.lines().find_map(|l| l.strip_prefix(key)).map(str::to_owned);
    Some(WebApp { id, name: get("Name=")?, address: address_of(&get(ADDRESS)?)? })
}

pub fn find(paths: &Paths, id: &str) -> Res<WebApp> {
    all(paths).into_iter().find(|a| a.id == id).ok_or_else(|| {
        let all: Vec<String> = all(paths).into_iter().map(|a| a.id).collect();
        Failure(format!("There is no web page \"{id}\". There are: {}.", all.join(", ")))
    })
}

/// Leaves it among the applications. It asks the page for its icon, so it takes a moment.
pub fn add(paths: &Paths, name: &str, address: &str) -> Result<WebApp, Failed> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let id = id_of(&name);
    if id.is_empty() || name.chars().count() > 60 || name.chars().any(|c| c.is_control() || c == '\\') {
        return Err(Failed::BadName);
    }
    let app = WebApp { id, name, address: address_of(address).ok_or(Failed::BadAddress)? };
    if app.entry(paths).exists() {
        return Err(Failed::Taken);
    }
    let icon = if Path::new(PAPIRUS).join(format!("{}.svg", app.id)).exists() {
        app.id.clone()
    } else if let Some(png) = icon(&app.address) {
        let file = app.home(paths).join("icon.png");
        at(&file, fs::create_dir_all(app.home(paths)).and_then(|()| fs::write(&file, png)))?;
        file.to_string_lossy().into_owned()
    } else {
        "web-browser".into()
    };
    let text = format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec=drg app open {}\nIcon={icon}\nCategories=Network;\nStartupWMClass={}\n{ADDRESS}{}\n",
        app.name, app.id, app.class(), app.address
    );
    paths::write_file(&app.entry(paths), &text)?;
    Ok(app)
}

/// With its session: whoever adds it again has to sign in again.
pub fn remove(paths: &Paths, app: &WebApp) -> Result<(), Failed> {
    if is_running(&app.profile(paths)) {
        return Err(Failed::Open);
    }
    let gone = |file: &Path, r: std::io::Result<()>| at(file, r.or_else(|e| if e.kind() == ErrorKind::NotFound { Ok(()) } else { Err(e) }));
    gone(&app.home(paths), fs::remove_dir_all(app.home(paths)))?;
    gone(&app.entry(paths), fs::remove_file(app.entry(paths)))?;
    Ok(())
}

/// Goes to its window, or opens it. It becomes Firefox, so it only comes back if it went wrong
/// or there was a window already.
pub fn open(paths: &Paths, app: &WebApp) -> Res<()> {
    let (class, profile) = (app.class(), app.profile(paths));
    // Firefox would answer a second start with another tab. While it starts or closes there is
    // no window, and it is a matter of waiting.
    for _ in 0..40 {
        if has_window(&class) {
            let way = format!("hl.dsp.focus({{ window = \"class:^({class})$\" }})");
            let _ = Command::new("hyprctl").args(["dispatch", &way]).stdout(Stdio::null()).stderr(Stdio::null()).status();
            return Ok(());
        }
        if !is_running(&profile) {
            break;
        }
        thread::sleep(Duration::from_millis(250));
    }
    // Each time, so that they are those of this version.
    paths::write_file(&profile.join("user.js"), PREFS)?;
    paths::write_file(&profile.join("chrome/userChrome.css"), STYLE)?;
    let e = Command::new("firefox").arg("--profile").arg(&profile).args(["--name", &class, &app.address]).exec();
    Err(Failure(format!("Cannot open Firefox: {e}")))
}

fn has_window(class: &str) -> bool {
    let Ok(out) = Command::new("hyprctl").args(["clients", "-j"]).stderr(Stdio::null()).output() else { return false };
    serde_json::from_slice::<Value>(&out.stdout).ok().and_then(|v| v.as_array().map(|all| all.iter().any(|c| c["class"] == class))).unwrap_or(false)
}

/// Firefox leaves who has the profile in a link, `127.0.0.1:+1234`, also if it breaks.
fn is_running(profile: &Path) -> bool {
    let Some(pid) = fs::read_link(profile.join("lock")).ok().and_then(|l| l.to_str()?.rsplit_once('+')?.1.parse::<u32>().ok()) else { return false };
    let wanted = profile.as_os_str().as_encoded_bytes();
    fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|line| line.split(|b| *b == 0).any(|word| word == wanted))
}

/// What the address answers, and the address it ended up at.
fn fetch(address: &str) -> Option<(Vec<u8>, String)> {
    let limits = ["--silent", "--fail", "--location", "--max-redirs", "5", "--max-time", "8", "--max-filesize", "2000000", "--proto", "=http,https"];
    // Some pages only answer to browsers.
    let as_browser = ["--compressed", "--user-agent", "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0"];
    let out = Command::new("curl").args(limits).args(as_browser).args(["--write-out", "\n%{url_effective}", "--", address]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    let cut = out.stdout.iter().rposition(|b| *b == b'\n')?;
    let end = String::from_utf8(out.stdout[cut + 1..].to_vec()).ok()?;
    out.status.success().then(|| (out.stdout[..cut].to_vec(), end))
}

fn icon(address: &str) -> Option<Vec<u8>> {
    let (page, end) = fetch(address)?;
    let mut all = icons(&String::from_utf8_lossy(&page));
    all.truncate(4);
    all.push("/apple-touch-icon.png".into());
    all.iter().filter_map(|i| fetch(&join(&end, i)?)).map(|(file, _)| file).find(|file| file.starts_with(PNG))
}

/// The icons that a page names, the best first.
fn icons(page: &str) -> Vec<String> {
    // In ASCII, so that the places are the same in both.
    let low = page.to_ascii_lowercase();
    let mut all: Vec<(u32, String)> = low
        .match_indices("<link")
        .filter_map(|(from, _)| {
            let tag = &page[from..from + low[from..].find('>')?];
            let (rel, href) = (attribute(tag, "rel")?.to_ascii_lowercase(), attribute(tag, "href")?);
            let size = attribute(tag, "sizes").and_then(|s| s.split(['x', 'X']).next()?.parse().ok()).unwrap_or(0);
            let points = if rel.contains("apple-touch-icon") { 180.max(size) } else if rel.split_whitespace().any(|r| r == "icon") { size } else { return None };
            let other = [".svg", ".ico", ".jpg"].iter().any(|e| href.split('?').next().unwrap_or_default().ends_with(e));
            (!other).then(|| (points, href.replace("&amp;", "&")))
        })
        .collect();
    all.sort_by_key(|(points, _)| std::cmp::Reverse(*points));
    all.into_iter().map(|(_, href)| href).collect()
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    let from = low.match_indices(&format!("{name}=")).map(|(at, _)| at).find(|at| low[..*at].ends_with(|c: char| c.is_ascii_whitespace()))? + name.len() + 1;
    let rest = &tag[from..];
    let value = match rest.chars().next()? {
        q @ ('"' | '\'') => rest[1..].split(q).next()?,
        _ => rest.split(|c: char| c.is_ascii_whitespace()).next()?,
    };
    Some(value.trim().to_owned())
}

/// Where a link of a page leads.
fn join(page: &str, link: &str) -> Option<String> {
    let (scheme, rest) = page.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    let whole = if link.starts_with("https://") || link.starts_with("http://") {
        link.to_owned()
    } else if let Some(other) = link.strip_prefix("//") {
        format!("{scheme}://{other}")
    } else if link.starts_with('/') {
        format!("{scheme}://{host}{link}")
    } else {
        let path = rest[host.len()..].split(['?', '#']).next()?;
        format!("{scheme}://{host}{}/{link}", path.rsplit_once('/').map_or("", |(folder, _)| folder))
    };
    address_of(&whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        let good = |t: &str| address_of(t).unwrap_or_default();
        assert_eq!(good(" music.apple.com/es "), "https://music.apple.com/es");
        assert_eq!(good("HTTP://nas:8080"), "http://nas:8080");
        assert_eq!(good("https://a.es/?q=1%20b#c"), "https://a.es/?q=1%20b#c");
        for bad in ["", "two words", "file:///etc/passwd", "javascript:alert(1)", "https://", "-x", "https://a.es/\"x", "https://a.es\nExec=x", "https://me@a.es", "https://a:b", "about:config"] {
            assert_eq!(address_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn names() {
        assert_eq!((id_of("Apple Music"), id_of("  Canción 2: ¡ya! "), id_of("../..")), ("apple-music".into(), "cancion-2-ya".into(), String::new()));
    }

    #[test]
    fn icons_of_a_page() {
        let page = r#"<LINK rel="icon" href="/f.ico"><link rel=icon sizes="32x32" href=small.png><link data-rel="x" href="/touch.png?a=1&amp;b=2" rel="apple-touch-icon"><link rel="stylesheet" href="s.css"><link rel="mask-icon" href="m.png"><link rel="icon" sizes="512x512" href="//cdn.es/big.png">"#;
        assert_eq!(icons(page), ["//cdn.es/big.png", "/touch.png?a=1&b=2", "small.png"]);
        assert!(icons("<link rel=\"icon\" href=\"ñ").is_empty());
        let at = |link: &str| join("https://a.es/b/c?d=/e", link).unwrap();
        assert_eq!((at("x.png"), at("/x.png"), at("//c.es/x.png")), ("https://a.es/b/x.png".into(), "https://a.es/x.png".into(), "https://c.es/x.png".to_owned()));
        assert_eq!((join("https://a.es", "x.png").unwrap(), join("https://a.es", "data:image/png,x")), ("https://a.es/x.png".into(), Some("https://a.es/data:image/png,x".into())));
    }
}

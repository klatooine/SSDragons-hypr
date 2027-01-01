//! Themes made by other people. Whoever wrote one is a stranger, so only what cannot run is
//! taken: a `theme.toml`, checked value by value, and pictures. No shaders and no fonts.
//! Everything else in their repo is never written to the disk.
//!
//! The gallery is the `gallery` folder of this repo: for each theme, where it is and the one
//! commit that somebody reviewed. A commit names its contents, so its author cannot change
//! them later, and the list arrives signed, with the rest of drg.

use std::{
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde::{Deserialize, Serialize};

use crate::{
    Failure, Res, apply, at,
    paths::{self, Paths},
    settings::{self, Prefs},
    theme::{Color, Theme, valid_name},
    wallpapers,
};

/// Where an installed theme says where it came from. Without it, the folder is the person's own.
const SOURCE: &str = ".source.toml";
const MAX_TOML: u64 = 64 * 1024;
const MAX_PICTURE: u64 = 10 * 1024 * 1024;
const MAX_PICTURES: usize = 12;
/// What git may write, in KiB, and for how many seconds.
const MAX_DOWNLOAD: &str = "204800";
const MAX_SECONDS: &str = "300";
/// The commands of `drg theme`, which a theme with that name would hide.
const RESERVED: [&str; 6] = ["next", "gallery", "add", "remove", "update", "help"];

/// The fonts that drg brings. Another one would be drawn as who knows what.
pub const UI_FONTS: [&str; 3] = ["Nunito", "Chakra Petch", "JetBrains Mono"];
pub const DISPLAY_FONTS: [&str; 10] = [
    "Bangers", "Black Ops One", "Comfortaa", "New Rocker", "Oxanium SemiBold", "Racing Sans One", "Righteous", "Tilt Neon", "VT323", "Zen Dots",
];
const MONO_FONT: &str = "JetBrains Mono";

/// `gallery/<name>.toml`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    #[serde(skip)]
    pub id: String,
    pub address: String,
    pub commit: String,
    pub author: String,
    /// Of the theme and its pictures.
    pub license: String,
    pub about: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Source {
    address: String,
    commit: String,
    /// Whether it came from the gallery, and so follows it.
    reviewed: bool,
}

#[derive(Debug)]
pub struct Added {
    pub id: String,
    pub title: String,
    pub commit: String,
    pub reviewed: bool,
}

/// What is taken from a repo, already checked.
struct Parcel {
    commit: String,
    toml: String,
    theme: Theme,
    pictures: Vec<(String, Vec<u8>)>,
}

impl Entry {
    fn parse(id: &str, text: &str) -> Res<Self> {
        let e: Self = toml::from_str(text).map_err(|e| Failure(e.to_string()))?;
        if !valid_name(id) || RESERVED.contains(&id) {
            return Err("that name will not do.".into());
        }
        if address_of(&e.address).as_ref() != Some(&e.address) {
            return Err("address has to be the https address of a git repo, without .git.".into());
        }
        if !is_commit(&e.commit) {
            return Err("commit has to be whole: 40 digits, not a branch or a tag.".into());
        }
        for (field, text) in [("author", &e.author), ("license", &e.license), ("about", &e.about)] {
            if text.trim().is_empty() || text.chars().count() > 200 || !is_plain(text) {
                return Err(Failure(format!("{field} is empty, too long or has odd characters.")));
            }
        }
        Ok(Self { id: id.to_owned(), ..e })
    }
}

/// The reviewed themes, by name, and what is wrong with the rest.
pub fn all(paths: &Paths) -> (Vec<Entry>, Vec<Failure>) {
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for file in fs::read_dir(paths.repo.join("gallery")).into_iter().flatten().flatten() {
        let path = file.path();
        if path.extension().is_none_or(|e| e != "toml") {
            continue;
        }
        let id = path.file_stem().unwrap_or_default().to_string_lossy();
        match at(&path, fs::read_to_string(&path)).and_then(|t| Entry::parse(&id, &t)) {
            Ok(e) => good.push(e),
            Err(e) => bad.push(Failure(format!("gallery/{id}.toml: {e}"))),
        }
    }
    good.sort_by(|a, b| a.id.cmp(&b.id));
    (good, bad)
}

fn is_commit(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Letters of any language and ordinary signs: nothing that turns the text around, hides or
/// means something to a terminal or to a file of settings.
fn is_plain(s: &str) -> bool {
    s.chars().all(|c| c.is_alphanumeric() || " -_.,:'&+!?()/#@".contains(c))
}

/// `github.com/ana/drg-theme-sea.git` to a whole address. Nothing but https.
fn address_of(typed: &str) -> Option<String> {
    if cfg!(test) && typed.starts_with("file:///") {
        return Some(typed.to_owned());
    }
    let rest = typed.trim().strip_prefix("https://").unwrap_or(typed.trim()).trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let mut parts = rest.split('/');
    let host = parts.next()?;
    let good = |p: &str| !p.is_empty() && !p.starts_with(['.', '-']) && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
    let path: Vec<&str> = parts.collect();
    (rest.len() <= 200 && host.contains('.') && good(host) && path.len() >= 2 && path.iter().all(|p| good(p))).then(|| format!("https://{rest}"))
}

/// The name of the theme, from that of its repo.
fn id_of(address: &str) -> Res<String> {
    let name = address.rsplit('/').next().unwrap_or_default().to_ascii_lowercase().replace('.', "-");
    let name = ["ssdragons-theme-", "ssdragons-", "drg-theme-", "drg-"].iter().find_map(|p| name.strip_prefix(p)).unwrap_or(&name);
    let name = name.strip_suffix("-theme").unwrap_or(name);
    if !valid_name(name) || RESERVED.contains(&name) {
        return Err(Failure(format!("A theme cannot be called \"{name}\": it takes its name from that of the repo.")));
    }
    Ok(name.to_owned())
}

/// A folder of ours while it is being filled. It goes away whatever happens.
struct Scratch(PathBuf);

impl Scratch {
    /// Beside the themes, to move it there in one go. The dot keeps it from being taken for one.
    fn new(paths: &Paths, what: &str) -> Res<Self> {
        let path = paths.private.join(format!(".{what}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        at(&path, fs::create_dir_all(&path))?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// git without the settings of the person, and with a limit on what it writes and on how long.
/// Nothing is ever checked out: no links, filters or hooks of theirs.
fn git(dir: &Path, args: &[&str]) -> Command {
    let mut c = Command::new("timeout");
    c.args([MAX_SECONDS, "bash", "-c", "ulimit -f \"$1\"; shift; exec git \"$@\"", "drg-theme", MAX_DOWNLOAD, "--git-dir"]).arg(dir);
    c.args(["-c", "transfer.unpackLimit=1", "-c", "transfer.fsckObjects=true", "-c", "gc.auto=0", "-c", "maintenance.auto=false"]).args(args);
    c.env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_TERMINAL_PROMPT", "0").env("LC_ALL", "C");
    c.env("GIT_ALLOW_PROTOCOL", if cfg!(test) { "https:file" } else { "https" });
    c.stdin(Stdio::null()).stderr(Stdio::piped()).stdout(Stdio::piped());
    c
}

fn output(mut c: Command) -> Res<Vec<u8>> {
    let o = c.output().map_err(|e| Failure(format!("Cannot run git: {e}")))?;
    if !o.status.success() {
        let text = String::from_utf8_lossy(&o.stderr);
        let why: String = text.lines().last().unwrap_or("it took too long or it is too big").chars().filter(|c| !c.is_control()).take(300).collect();
        return Err(Failure(format!("It could not be downloaded: {why}")));
    }
    Ok(o.stdout)
}

/// One file of the commit, never more than `max`.
fn blob(git_dir: &Path, sha: &str, max: u64) -> Res<Vec<u8>> {
    let bad = |e: std::io::Error| Failure(format!("Cannot run git: {e}"));
    let mut child = git(git_dir, &["cat-file", "blob", sha]).stderr(Stdio::null()).spawn().map_err(bad)?;
    let mut data = Vec::new();
    let read = child.stdout.take().map(|o| o.take(max + 1).read_to_end(&mut data));
    let ok = child.wait().map_err(bad)?.success();
    if !ok || data.len() as u64 > max || !matches!(read, Some(Ok(_))) {
        return Err("A file of the theme could not be read.".into());
    }
    Ok(data)
}

/// Downloads that commit, or the last one, and takes what a theme may have.
fn fetch(paths: &Paths, address: &str, commit: Option<&str>) -> Res<Parcel> {
    let scratch = Scratch::new(paths, "git")?;
    let dir = scratch.0.as_path();
    output(git(dir, &["init", "--quiet", "--bare", "--template="]))?;
    output(git(dir, &["fetch", "--quiet", "--depth=1", "--no-tags", "--no-recurse-submodules", address, commit.unwrap_or("HEAD")]))?;
    let commit = String::from_utf8_lossy(&output(git(dir, &["rev-parse", "FETCH_HEAD^{commit}"]))?).trim().to_owned();
    let list = output(git(dir, &["ls-tree", "-l", "-z", "--full-tree", &commit, "--", "theme.toml", "wallpapers/"]))?;

    let (mut toml, mut pictures) = (None, Vec::new());
    for line in list.split(|b| *b == 0).filter(|l| !l.is_empty()) {
        let line = std::str::from_utf8(line).map_err(|_| "There is a file with an odd name.")?;
        let (about, name) = line.split_once('\t').ok_or("git gave an odd answer.")?;
        let [mode, "blob", sha, size] = about.split_whitespace().collect::<Vec<_>>()[..] else {
            return Err("There can only be pictures in wallpapers, without folders.".into());
        };
        if !mode.starts_with("100") {
            return Err("There are links in the theme. It has to be the files themselves.".into());
        }
        let size: u64 = size.parse().map_err(|_| "git gave an odd answer.")?;
        if name == "theme.toml" {
            if size > MAX_TOML {
                return Err("theme.toml is over 64 KB.".into());
            }
            toml = Some(String::from_utf8(blob(dir, sha, MAX_TOML)?).map_err(|_| "theme.toml is not text.")?);
            continue;
        }
        let file = name.strip_prefix("wallpapers/").unwrap_or(name);
        check_picture_name(file)?;
        if size > MAX_PICTURE {
            return Err(Failure(format!("{file} is over 10 MB.")));
        }
        if pictures.len() == MAX_PICTURES {
            return Err(Failure(format!("It has more than {MAX_PICTURES} wallpapers.")));
        }
        pictures.push((file.to_owned(), blob(dir, sha, MAX_PICTURE)?));
    }
    let toml = toml.ok_or("There is no theme.toml at the top of that repo, so it is not a theme.")?;
    if pictures.is_empty() {
        return Err("It has no pictures in wallpapers.".into());
    }
    let theme = Theme::parse(&toml).map_err(|e| Failure(format!("theme.toml: {e}")))?;
    check_theme(&theme)?;
    for (file, data) in &pictures {
        check_picture(file, data)?;
    }
    Ok(Parcel { commit, toml, theme, pictures })
}

/// What is asked of a theme made by somebody else, apart from being one.
fn check_theme(t: &Theme) -> Res<()> {
    if t.scene.is_some() {
        return Err("It has an animated scene, which is a program for the graphics card, and those are not accepted from other people. Without [scene] in theme.toml, drg animates its wallpaper.".into());
    }
    if !is_plain(&t.title) || t.title.chars().count() > 40 {
        return Err("The title is too long or has odd characters.".into());
    }
    let f = &t.fonts;
    if !UI_FONTS.contains(&f.ui.as_str()) {
        return Err(Failure(format!("fonts.ui has to be one of these: {}.", UI_FONTS.join(", "))));
    }
    if f.mono != MONO_FONT {
        return Err(Failure(format!("fonts.mono has to be {MONO_FONT}.")));
    }
    if f.display.as_ref().is_some_and(|d| !DISPLAY_FONTS.contains(&d.name.as_str())) {
        return Err(Failure(format!("fonts.display has to be one of these: {}.", DISPLAY_FONTS.join(", "))));
    }
    // Notices, passwords and errors have to be seen.
    let c = &t.colors;
    let pairs = [
        ("text", c.text, "bar", c.bar),
        ("text", c.text, "panel", c.panel),
        ("text", c.text, "window", c.window),
        ("text", c.text, "raised", c.raised),
        ("muted", c.muted, "panel", c.panel),
        ("ink", c.ink, "accent", c.accent),
        ("alert", c.alert, "panel", c.panel),
        ("terminal.foreground", t.terminal.foreground.unwrap_or(c.text), "window", c.window),
    ];
    for (over, a, under, b) in pairs {
        if a.a != 255 || b.a != 255 {
            return Err(Failure(format!("{over} and {under} cannot be transparent.")));
        }
        let contrast = a.contrast(b);
        // The one for the errors is large and has an icon.
        let least = if over == "alert" { 3.0 } else { 4.5 };
        if contrast < least {
            return Err(Failure(format!("{over} cannot be read on {under}: their contrast is {contrast:.1} and has to be {least} or more.")));
        }
    }
    Ok(())
}

fn check_picture_name(file: &str) -> Res<()> {
    let plain = file.len() <= 80 && !file.starts_with(['.', '-']) && file.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
    if !plain {
        return Err("The names of the wallpapers can only have letters, digits, hyphens and dots.".into());
    }
    if format_of(file).is_none() {
        return Err(Failure(format!("{file} is not a .jpg, .png or .webp picture.")));
    }
    Ok(())
}

fn format_of(file: &str) -> Option<image::ImageFormat> {
    match file.rsplit_once('.')?.1 {
        "jpg" | "jpeg" => Some(image::ImageFormat::Jpeg),
        "png" => Some(image::ImageFormat::Png),
        "webp" => Some(image::ImageFormat::WebP),
        _ => None,
    }
}

/// Opens it whole: one that is broken, or a small file that fills the memory, stops here.
fn check_picture(file: &str, data: &[u8]) -> Res<image::DynamicImage> {
    let format = format_of(file).ok_or("It is not a picture.")?;
    if image::guess_format(data).ok() != Some(format) {
        return Err(Failure(format!("{file} is not what its name says.")));
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(data), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    reader.limits(limits);
    let picture = reader.decode().map_err(|e| Failure(format!("{file}: {e}")))?;
    if picture.width() < 1280 || picture.height() < 720 {
        return Err(Failure(format!("{file} is smaller than 1280x720.")));
    }
    Ok(picture)
}

fn source(paths: &Paths, id: &str) -> Option<Source> {
    toml::from_str(&fs::read_to_string(paths.private.join(id).join(SOURCE)).ok()?).ok()
}

/// Installs a theme by its name in the gallery or by the address of its repo.
pub fn add(paths: &Paths, what: &str) -> Res<Added> {
    let (reviewed, _) = all(paths);
    if let Some(e) = reviewed.iter().find(|e| e.id == what) {
        return install(paths, &e.id, &e.address, Some(&e.commit));
    }
    if !what.contains('/') {
        return Err(Failure(format!("There is no \"{what}\" in the gallery. \"drg theme gallery\" lists them, and the newest arrive with \"drg update\".")));
    }
    let address = address_of(what).ok_or("That is not the address of a theme. It looks like https://github.com/somebody/their-theme.")?;
    // By its address too, what is installed is what was reviewed.
    if let Some(e) = reviewed.iter().find(|e| e.address.eq_ignore_ascii_case(&address)) {
        return install(paths, &e.id, &e.address, Some(&e.commit));
    }
    let id = id_of(&address)?;
    if reviewed.iter().any(|e| e.id == id) {
        return Err(Failure(format!("There is another theme called \"{id}\" in the gallery.")));
    }
    install(paths, &id, &address, None)
}

fn install(paths: &Paths, id: &str, address: &str, commit: Option<&str>) -> Res<Added> {
    let target = paths.private.join(id);
    if paths.themes().join(id).exists() {
        return Err(Failure(format!("drg already has a theme called \"{id}\".")));
    }
    let before = source(paths, id);
    match &before {
        None if target.exists() => return Err(Failure(format!("You already have a theme of your own called \"{id}\", in {}.", target.display()))),
        Some(s) if !s.address.eq_ignore_ascii_case(address) => {
            return Err(Failure(format!("You already have another theme called \"{id}\", from {}. \"drg theme remove {id}\" takes it out.", s.address)));
        }
        _ => {}
    }
    let parcel = fetch(paths, address, commit)?;
    let scratch = Scratch::new(paths, "theme")?;
    let new = &scratch.0;
    paths::write_file(&new.join("theme.toml"), &ours(&parcel.toml)?)?;
    for (file, data) in &parcel.pictures {
        let path = new.join("wallpapers").join(file);
        at(&path, fs::create_dir_all(new.join("wallpapers")).and_then(|()| fs::write(&path, data)))?;
    }
    let source = Source { address: address.to_owned(), commit: parcel.commit.clone(), reviewed: commit.is_some() };
    paths::write_file(&new.join(SOURCE), &toml::to_string(&source).map_err(|e| Failure(e.to_string()))?)?;

    let own = paths.wallpapers.join(id);
    if before.is_some() {
        // The pictures that changed are handed out again. The same ones stay as they were.
        wallpapers::take_back(&target.join("wallpapers"), &own, |file, data| !parcel.pictures.iter().any(|(f, d)| f == file && d == data))?;
        let old = Scratch::new(paths, "old")?;
        at(&target, fs::rename(&target, old.0.join("theme")))?;
        if let Err(e) = fs::rename(new, &target) {
            let _ = fs::rename(old.0.join("theme"), &target);
            return at(&target, Err(e));
        }
    } else {
        at(&target, fs::rename(new, &target))?;
    }
    let installed = Theme { id: id.to_owned(), dirs: vec![target], own, ..parcel.theme };
    wallpapers::hand_out(&installed)?;
    Ok(Added { id: id.to_owned(), title: installed.title, commit: parcel.commit, reviewed: source.reviewed })
}

/// Their `theme.toml`, after ours in the list and out of the random ones until it is ticked.
fn ours(text: &str) -> Res<String> {
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| Failure(e.to_string()))?;
    doc["rotation"] = toml_edit::value(false);
    doc["order"] = toml_edit::value(1000);
    Ok(doc.to_string())
}

/// Takes out a theme that was added, with its pictures. Those of the person stay.
pub fn remove(paths: &Paths, id: &str) -> Res<()> {
    if !valid_name(id) || source(paths, id).is_none() {
        return Err(Failure(format!("\"{id}\" is not a theme added with \"drg theme add\".")));
    }
    let target = paths.private.join(id);
    let own = paths.wallpapers.join(id);
    wallpapers::take_back(&target.join("wallpapers"), &own, |_, _| true)?;
    at(&target, fs::remove_dir_all(&target))?;
    wallpapers::forget(&own);
    if Prefs::load(paths)?.theme == id {
        settings::update(paths, &["theme"], Prefs::default().theme.as_str())?;
        apply::apply(paths)?;
    }
    Ok(())
}

/// Brings the themes of the gallery to the version reviewed last. Those added by address stay
/// as they are. Returns what there is to tell.
pub fn update(paths: &Paths) -> Res<Vec<String>> {
    let (reviewed, _) = all(paths);
    let (mut told, mut failures) = (Vec::new(), Vec::new());
    let mut ids: Vec<String> = fs::read_dir(&paths.private).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    ids.sort();
    for id in ids.iter().filter(|id| valid_name(id)) {
        let Some(now) = source(paths, id).filter(|s| s.reviewed) else { continue };
        match reviewed.iter().find(|e| e.id == *id && e.address.eq_ignore_ascii_case(&now.address)) {
            None => told.push(format!("{id} is no longer in the gallery. \"drg theme remove {id}\" takes it out.")),
            Some(e) if e.commit == now.commit => {}
            Some(e) => match install(paths, id, &e.address, Some(&e.commit)) {
                Ok(a) => told.push(format!("{}: new version", a.title)),
                Err(e) => failures.push(format!("{id}: {e}")),
            },
        }
    }
    if failures.is_empty() { Ok(told) } else { Err(Failure([told, failures].concat().join("\n"))) }
}

#[derive(Serialize)]
struct Card<'a> {
    id: &'a str,
    title: &'a str,
    author: &'a str,
    license: &'a str,
    about: &'a str,
    address: &'a str,
    commit: &'a str,
    corners: String,
    font: &'a str,
    colors: std::collections::BTreeMap<&'static str, String>,
    terminal: Vec<String>,
    /// Inside the folder.
    pictures: Vec<String>,
}

/// Downloads the themes of the gallery, or those named, checks them as when they are installed,
/// and leaves what the website and whoever reviews them need: `index.json` and small pictures.
pub fn export(paths: &Paths, to: &Path, only: &[&str]) -> Res<usize> {
    let (entries, bad) = all(paths);
    let mut bad: Vec<String> = bad.iter().map(ToString::to_string).collect();
    bad.extend(only.iter().filter(|n| !entries.iter().any(|e| e.id == **n)).map(|n| format!("{n}: it is not in the gallery.")));
    let mut cards = Vec::new();
    at(to, fs::create_dir_all(to))?;
    for e in entries.iter().filter(|e| only.is_empty() || only.contains(&e.id.as_str())) {
        if paths.themes().join(&e.id).exists() {
            bad.push(format!("{}: drg already has a theme with that name.", e.id));
            continue;
        }
        match fetch(paths, &e.address, Some(&e.commit)).and_then(|p| card(e, &p, to)) {
            Ok(c) => cards.push(c),
            Err(why) => bad.push(format!("{}: {why}", e.id)),
        }
    }
    let index = serde_json::to_string_pretty(&cards).map_err(|e| Failure(e.to_string()))?;
    paths::write_file(&to.join("index.json"), &(index + "\n"))?;
    if bad.is_empty() { Ok(cards.len()) } else { Err(Failure(bad.join("\n"))) }
}

fn card(e: &Entry, p: &Parcel, to: &Path) -> Res<serde_json::Value> {
    let hex = |c: Color| format!("#{}", c.hex());
    let (t, c) = (&p.theme, &p.theme.colors);
    let mut pictures = Vec::new();
    at(to, fs::create_dir_all(to.join(&e.id)))?;
    for (n, (file, data)) in p.pictures.iter().enumerate() {
        let name = format!("{}/{}.jpg", e.id, n + 1);
        let path = to.join(&name);
        // Drawn again from its dots: nothing else that was in the file goes on.
        let small = check_picture(file, data)?.resize(1280, 1280, image::imageops::FilterType::Triangle).into_rgb8();
        small.save_with_format(&path, image::ImageFormat::Jpeg).map_err(|e| Failure(format!("{}: {e}", path.display())))?;
        pictures.push(name);
    }
    serde_json::to_value(Card {
        id: &e.id,
        title: &t.title,
        author: &e.author,
        license: &e.license,
        about: &e.about,
        address: &e.address,
        commit: &e.commit,
        corners: format!("{:?}", t.windows.corners).to_lowercase(),
        font: t.fonts.display.as_ref().map_or(&t.fonts.ui, |d| &d.name),
        colors: [
            ("bar", c.bar), ("panel", c.panel), ("window", c.window), ("raised", c.raised), ("line", c.line), ("text", c.text),
            ("muted", c.muted), ("accent", c.accent), ("second", c.second), ("ink", c.ink), ("alert", c.alert),
        ].into_iter().map(|(k, v)| (k, hex(v))).collect(),
        terminal: t.terminal.normal.iter().chain(&t.terminal.bright).map(|c| hex(*c)).collect(),
        pictures,
    }).map_err(|e| Failure(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    struct Lab {
        root: tempfile::TempDir,
        paths: Paths,
    }

    const SPACE: &str = include_str!("../../../themes/space/theme.toml");

    fn good() -> String {
        SPACE.split("[scene]").next().unwrap().replace("title = \"Space\"", "title = \"Sea\"")
    }

    impl Lab {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let d = root.path();
            let paths = Paths {
                repo: d.join("drg"),
                private: d.join("data/drg/themes"),
                wallpapers: d.join("wallpapers"),
                settings: d.join("settings.toml"),
                state: d.join("state"),
                data: d.join("data"),
                config: d.join("config"),
            };
            fs::create_dir_all(paths.repo.join("gallery")).unwrap();
            fs::create_dir_all(paths.repo.join("themes/space")).unwrap();
            fs::write(paths.repo.join("themes/space/theme.toml"), SPACE).unwrap();
            let lab = Self { root, paths };
            fs::create_dir_all(lab.theirs().join("wallpapers")).unwrap();
            lab.sh("git init -q -b main");
            lab.write("theme.toml", good().as_bytes());
            lab.write("wallpapers/sea.png", &png(1280, 720, 1));
            lab
        }

        fn theirs(&self) -> PathBuf {
            self.root.path().join("drg-theme-sea")
        }

        fn address(&self) -> String {
            format!("file://{}", self.theirs().display())
        }

        fn write(&self, file: &str, data: &[u8]) {
            fs::write(self.theirs().join(file), data).unwrap();
        }

        fn sh(&self, script: &str) -> String {
            let o = Command::new("bash").args(["-ec", script]).current_dir(self.theirs()).output().unwrap();
            assert!(o.status.success(), "{script}: {}", String::from_utf8_lossy(&o.stderr));
            String::from_utf8(o.stdout).unwrap().trim().to_owned()
        }

        fn commit(&self) -> String {
            self.sh("git add -A; git -c user.name=a -c user.email=a@example.com -c commit.gpgsign=false commit -qm x; git rev-parse HEAD")
        }

        fn review(&self, commit: &str) {
            let text = format!("address = \"{}\"\ncommit = \"{commit}\"\nauthor = \"Ana\"\nlicense = \"MIT\"\nabout = \"Waves\"\n", self.address());
            fs::write(self.paths.repo.join("gallery/sea.toml"), text).unwrap();
        }

        fn refused(&self) -> String {
            self.commit();
            let why = add(&self.paths, &self.address()).unwrap_err().0;
            assert!(!self.paths.private.join("sea").exists());
            why
        }

        fn own(&self, file: &str) -> PathBuf {
            self.paths.wallpapers.join("sea").join(file)
        }
    }

    fn png(w: u32, h: u32, shade: u8) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image::RgbImage::from_pixel(w, h, image::Rgb([shade; 3])).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn only_the_theme_and_its_pictures_arrive() {
        let lab = Lab::new();
        lab.write("install.sh", b"touch /tmp/no");
        fs::create_dir(lab.theirs().join("scene")).unwrap();
        lab.write("scene/scene.wgsl", b"loop {}");
        lab.commit();
        let a = add(&lab.paths, &lab.address()).unwrap();
        assert_eq!((a.id.as_str(), a.title.as_str(), a.reviewed), ("sea", "Sea", false));
        let mut files: Vec<String> = fs::read_dir(lab.paths.private.join("sea")).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        files.sort();
        assert_eq!(files, [SOURCE, "theme.toml", "wallpapers"]);
        assert!(lab.own("sea.png").is_file());
        // Nothing half done is left beside it.
        assert_eq!(fs::read_dir(&lab.paths.private).unwrap().count(), 1);
        let (themes, bad) = crate::theme::all(&lab.paths).unwrap();
        assert!(bad.is_empty());
        assert_eq!(themes.iter().map(|t| (t.id.as_str(), t.rotation)).collect::<Vec<_>>(), [("space", true), ("sea", false)]);
    }

    #[test]
    fn what_could_do_harm_is_refused() {
        let text = good();
        let cases = [
            (format!("{text}\n[scene]\nbase = \"a.png\"\nmask = \"b.png\"\n"), "graphics card"),
            (text.replace("ui = \"Nunito\"", "ui = \"Nunito; } * { color: red\""), "fonts.ui"),
            (text.replace("mono = \"JetBrains Mono\"", "mono = \"Comic Sans\""), "fonts.mono"),
            (text.replace("Oxanium SemiBold", "Wingdings"), "fonts.display"),
            (text.replace("title = \"Sea\"", "title = \"Sea\u{202e}\""), "title"),
            (text.replace("title = \"Sea\"", "title = \"Sea\"\nexec = \"rm\""), "exec"),
        ];
        let lab = Lab::new();
        for (toml, word) in cases {
            assert_ne!(toml, text);
            lab.write("theme.toml", toml.as_bytes());
            let why = lab.refused();
            assert!(why.contains(word), "{word}: {why}");
        }
        let mut t = Theme::parse(&text).unwrap();
        t.colors.text = t.colors.panel;
        assert!(check_theme(&t).unwrap_err().0.contains("cannot be read"));
        t = Theme::parse(&text).unwrap();
        t.colors.text.a = 0;
        assert!(check_theme(&t).unwrap_err().0.contains("transparent"));
    }

    #[test]
    fn bad_pictures_are_refused() {
        let lab = Lab::new();
        let cut = &png(1280, 720, 1)[..200];
        for (file, data, word) in [
            ("x.svg", b"<svg/>".as_slice(), "x.svg"),
            ("x.png", b"not a picture", "x.png"),
            ("x.jpg", &png(1280, 720, 1), "what its name says"),
            ("x.png", cut, "x.png"),
            ("x.png", &png(64, 64, 1), "smaller"),
            ("x.png", &png(8200, 720, 1), "x.png"),
            ("a b.png", &png(1280, 720, 1), "names"),
        ] {
            lab.write(&format!("wallpapers/{file}"), data);
            let why = lab.refused();
            assert!(why.contains(word), "{file}: {why}");
            fs::remove_file(lab.theirs().join("wallpapers").join(file)).unwrap();
        }
        symlink("/etc/passwd", lab.theirs().join("wallpapers/x.png")).unwrap();
        assert!(lab.refused().contains("links"));
        fs::remove_file(lab.theirs().join("wallpapers/x.png")).unwrap();
        fs::create_dir(lab.theirs().join("wallpapers/more")).unwrap();
        lab.write("wallpapers/more/x.png", &png(1280, 720, 1));
        assert!(lab.refused().contains("without folders"));
    }

    #[test]
    fn the_gallery_gives_what_was_reviewed_and_not_the_last() {
        let lab = Lab::new();
        let first = lab.commit();
        lab.review(&first);
        lab.write("wallpapers/sea.png", &png(1280, 720, 2));
        lab.write("wallpapers/new.png", &png(1280, 720, 3));
        let second = lab.commit();

        // By name and by address.
        for what in ["sea", &lab.address()] {
            let a = add(&lab.paths, what).unwrap();
            assert_eq!((a.commit.as_str(), a.reviewed), (first.as_str(), true));
        }
        assert!(update(&lab.paths).unwrap().is_empty());
        fs::write(lab.own("mine.png"), png(1280, 720, 9)).unwrap();

        lab.review(&second);
        assert_eq!(update(&lab.paths).unwrap(), ["Sea: new version"]);
        assert_eq!(fs::read(lab.own("sea.png")).unwrap(), png(1280, 720, 2));
        assert!(lab.own("new.png").exists() && lab.own("mine.png").exists());

        // What the person deleted or changed is theirs.
        fs::remove_file(lab.own("new.png")).unwrap();
        fs::write(lab.own("sea.png"), b"changed").unwrap();
        lab.write("theme.toml", good().replace("\"Sea\"", "\"Ocean\"").as_bytes());
        lab.review(&lab.commit());
        assert_eq!(update(&lab.paths).unwrap(), ["Ocean: new version"]);
        assert!(!lab.own("new.png").exists());
        assert_eq!(fs::read(lab.own("sea.png")).unwrap(), b"changed");

        fs::remove_file(lab.paths.repo.join("gallery/sea.toml")).unwrap();
        assert!(update(&lab.paths).unwrap()[0].contains("no longer"));
    }

    #[test]
    fn removing_leaves_what_is_of_the_person() {
        let lab = Lab::new();
        lab.commit();
        add(&lab.paths, &lab.address()).unwrap();
        remove(&lab.paths, "sea").unwrap();
        assert!(!lab.paths.private.join("sea").exists() && !lab.paths.wallpapers.join("sea").exists());

        add(&lab.paths, &lab.address()).unwrap();
        fs::write(lab.own("mine.png"), b"mine").unwrap();
        remove(&lab.paths, "sea").unwrap();
        assert!(!lab.own("sea.png").exists() && lab.own("mine.png").exists());

        // One made by hand, one of drg and a way out of the folder.
        fs::create_dir_all(lab.paths.private.join("sea")).unwrap();
        for id in ["sea", "space", "../themes", ""] {
            assert!(remove(&lab.paths, id).is_err(), "{id}");
        }
        assert!(add(&lab.paths, &lab.address()).unwrap_err().0.contains("of your own"));
    }

    #[test]
    fn the_website_gets_its_list() {
        let lab = Lab::new();
        lab.review(&lab.commit());
        let to = lab.root.path().join("out");
        assert_eq!(export(&lab.paths, &to, &[]).unwrap(), 1);
        let index: serde_json::Value = serde_json::from_str(&fs::read_to_string(to.join("index.json")).unwrap()).unwrap();
        assert_eq!((index[0]["id"].as_str(), index[0]["pictures"][0].as_str()), (Some("sea"), Some("sea/1.jpg")));
        assert!(to.join("sea/1.jpg").is_file());
        lab.review(&"0".repeat(40));
        assert!(export(&lab.paths, &to, &[]).unwrap_err().0.contains("sea"));
        assert!(export(&lab.paths, &to, &["sky"]).unwrap_err().0.contains("sky"));
    }

    #[test]
    fn addresses() {
        for typed in ["github.com/ana/Sea", "https://github.com/ana/Sea.git", " https://github.com/ana/Sea/ "] {
            assert_eq!(address_of(typed).as_deref(), Some("https://github.com/ana/Sea"), "{typed}");
        }
        for bad in ["http://a.com/b/c", "ext::sh -c id", "--upload-pack=x/a/b", "ssh://a.com/b/c", "https://me:pw@a.com/b/c", "git@github.com:a/b", "a.com/b", "a.com/../b", "a.com/b/c?d", "/etc/a/b"] {
            assert_eq!(address_of(bad), None, "{bad}");
        }
        assert_eq!(id_of("https://a.com/b/drg-theme-Sea").unwrap(), "sea");
        assert!(id_of("https://a.com/b/next").is_err() && id_of("https://a.com/b/drg-").is_err());
    }

    /// Ours follow the rules asked of the rest, and the gallery of this repo is well written.
    #[test]
    fn our_own_follow_the_rules() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for folder in fs::read_dir(repo.join("themes")).unwrap().flatten() {
            let mut t = Theme::parse(&fs::read_to_string(folder.path().join("theme.toml")).unwrap()).unwrap();
            t.scene = None;
            check_theme(&t).unwrap_or_else(|e| panic!("{}: {e}", t.title));
        }
        let (_, bad) = all(&Paths { repo, ..Lab::new().paths });
        assert!(bad.is_empty(), "{bad:?}");
    }
}

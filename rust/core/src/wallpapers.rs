use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use crate::{Failure, Res, settings::Prefs, at, theme::Theme};

const MAX_BYTES: u64 = 60 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wallpaper {
    pub file: String,
    pub path: PathBuf,
}

/// The extension according to the content, not to the name.
fn kind(path: &Path) -> Option<&'static str> {
    let mut header = [0u8; 12];
    fs::File::open(path).ok()?.read_exact(&mut header).ok()?;
    match header {
        [0xff, 0xd8, 0xff, ..] => Some("jpg"),
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P'] => Some("webp"),
        _ => None,
    }
}

/// The wallpapers of a theme: the pictures in the person's folder for it. Adding one
/// there is enough. Only if there are none, those that come with the theme.
pub fn of(theme: &Theme) -> Vec<Wallpaper> {
    let own = list([theme.own.clone()]);
    if own.is_empty() { list(theme.dirs.iter().map(|d| d.join("wallpapers"))) } else { own }
}

pub fn list(dirs: impl IntoIterator<Item = PathBuf>) -> Vec<Wallpaper> {
    let mut seen = BTreeMap::new();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else { continue };
        for e in entries.flatten() {
            let (path, file) = (e.path(), e.file_name().to_string_lossy().into_owned());
            if !file.starts_with('.') && path.is_file() && kind(&path).is_some() {
                seen.entry(file).or_insert(path);
            }
        }
    }
    seen.into_iter().map(|(file, path)| Wallpaper { file, path }).collect()
}

/// The names of the pictures already handed out, in the person's folder.
const GIVEN: &str = ".given";
/// Those handed out before they were written down.
const FIRST: [&str; 9] =
    ["cabin.jpg", "tokyo-1.jpg", "tokyo-2.jpg", "matrix-1.jpg", "ember-1.jpg", "arctic-1.jpg", "hills.jpg", "de_dust-1.jpg", "supersonic-1.jpg"];

/// Pictures that drg gave and no longer wants: theme, name, size and `fnv` of what it gave.
const RETIRED: [(&str, &str, u64, u64); 3] = [
    ("blade-rainner", "4-weary-runner.webp", 161574, 0x3c627482880552e1),
    ("blade-rainner", "6-wet-alley.webp", 302482, 0x9bde9ebb4ccf5451),
    ("dragon-ball", "kame-house.jpg", 1128952, 0x81012e74f5efcb8e),
];

/// FNV-1a: enough to know our own picture from another, not to trust a file.
fn fnv(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}

/// Takes the retired pictures out of the person's folder, only if they are the very
/// ones that drg put there: another with the same name, or one changed, stays.
fn retire(theme: &Theme) -> Res<()> {
    for (_, file, size, sum) in RETIRED.iter().filter(|r| r.0 == theme.id) {
        let path = theme.own.join(file);
        // A link is the person's own doing.
        if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() == *size) {
            continue;
        }
        if fnv(&at(&path, fs::read(&path))?) == *sum {
            at(&path, fs::remove_file(&path))?;
        }
    }
    Ok(())
}

/// Puts the pictures of the repo in the person's folders, each one only once: the new
/// ones arrive with an update, and what someone deletes stays deleted. The retired ones go.
pub fn hand_out(theme: &Theme) -> Res<usize> {
    let record = theme.own.join(GIVEN);
    let mut given: Vec<String> = match fs::read_to_string(&record) {
        Ok(text) => text.lines().map(str::to_owned).collect(),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return at(&record, Err(e)),
        Err(_) if theme.own.exists() => FIRST.map(str::to_owned).to_vec(),
        Err(_) => Vec::new(),
    };
    at(&theme.own, fs::create_dir_all(&theme.own))?;
    retire(theme)?;
    let mut copied = 0;
    for w in list(theme.dirs.iter().map(|d| d.join("wallpapers"))) {
        if given.contains(&w.file) {
            continue;
        }
        let to = theme.own.join(&w.file);
        // One of the person's own with the same name wins.
        if !to.exists() {
            at(&to, fs::copy(&w.path, &to))?;
            copied += 1;
        }
        given.push(w.file);
    }
    at(&record, fs::write(&record, given.join("\n") + "\n"))?;
    Ok(copied)
}

/// Takes the pictures of `given` that `which` picks out of the person's folder, only while they
/// are still the same: one changed stays. They can be handed out again.
pub fn take_back(given: &Path, own: &Path, which: impl Fn(&str, &[u8]) -> bool) -> Res<()> {
    let mut gone = Vec::new();
    for w in list([given.to_owned()]) {
        let (data, path) = (at(&w.path, fs::read(&w.path))?, own.join(&w.file));
        // A link is the person's own doing.
        let same = fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() == data.len() as u64);
        if which(&w.file, &data) && same && at(&path, fs::read(&path))? == data {
            at(&path, fs::remove_file(&path))?;
            gone.push(w.file);
        }
    }
    let record = own.join(GIVEN);
    if !gone.is_empty() && let Ok(text) = fs::read_to_string(&record) {
        let left: String = text.lines().filter(|l| !gone.iter().any(|g| g == l)).map(|l| format!("{l}\n")).collect();
        at(&record, fs::write(&record, left))?;
    }
    Ok(())
}

/// After the last picture of a theme that is gone: its folder goes too, if nothing else is in it.
pub fn forget(own: &Path) {
    let _ = fs::remove_file(own.join(GIVEN));
    let _ = fs::remove_dir(own);
}

/// The chosen one or, if it is gone, the first.
pub fn current(theme: &Theme, settings: &Prefs) -> Option<Wallpaper> {
    let list = of(theme);
    let chosen = settings.wallpapers.get(&theme.id);
    list.iter().find(|f| Some(&f.file) == chosen).or(list.first()).cloned()
}

pub fn next(theme: &Theme, settings: &Prefs) -> Option<Wallpaper> {
    let list = of(theme);
    let current = current(theme, settings)?;
    let i = list.iter().position(|f| *f == current)?;
    list.get((i + 1) % list.len()).cloned()
}

/// How long the one in view has been there, for when they take turns.
#[derive(Debug, Default)]
pub struct Turn(Option<(Seen, Instant)>);

/// The minutes asked for, the theme and its wallpaper.
type Seen = (u16, String, Option<String>);

impl Turn {
    /// Whether the next one is due. One chosen by hand, another theme or other minutes
    /// start the count again.
    pub fn is_over(&mut self, theme: &Theme, settings: &Prefs, now: Instant) -> bool {
        let every = settings.wallpaper_every;
        let seen = (every, theme.id.clone(), settings.wallpapers.get(&theme.id).cloned());
        let since = match &self.0 {
            Some((before, since)) if *before == seen => *since,
            _ => now,
        };
        let over = every > 0 && now.duration_since(since) >= Duration::from_secs(u64::from(every) * 60);
        self.0 = Some((seen, if over { now } else { since }));
        over
    }
}

fn clean(name: &str) -> String {
    let mut s = String::new();
    for c in name.to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'a'..='z' | '0'..='9' => c,
            _ => '-',
        };
        if c != '-' || !(s.is_empty() || s.ends_with('-')) {
            s.push(c);
        }
        if s.len() >= 60 {
            break;
        }
    }
    let s = s.trim_matches('-');
    if s.is_empty() { "wallpaper".into() } else { s.into() }
}

/// Copies a picture to that folder. Never overwrites another.
pub fn add(origin: &Path, target: &Path) -> Res<Wallpaper> {
    let data = at(origin, fs::metadata(origin))?;
    if !data.is_file() {
        return Err(Failure(format!("{} is not a file.", origin.display())));
    }
    if data.len() > MAX_BYTES {
        return Err(Failure(format!("{} is over 60 MB.", origin.display())));
    }
    let ext = kind(origin).ok_or_else(|| Failure(format!("{} is not a JPG, PNG or WebP picture.", origin.display())))?;
    at(target, fs::create_dir_all(target))?;
    let base = clean(&origin.file_stem().unwrap_or_default().to_string_lossy());
    for n in 1..1000 {
        let file = if n == 1 { format!("{base}.{ext}") } else { format!("{base}-{n}.{ext}") };
        let path = target.join(&file);
        // create_new fails if it already exists, so nothing can be overwritten.
        match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut output) => {
                let copied = fs::File::open(origin).and_then(|mut e| std::io::copy(&mut e, &mut output));
                if copied.is_err() {
                    let _ = fs::remove_file(&path);
                }
                at(&path, copied)?;
                return Ok(Wallpaper { file, path });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return at(&path, Err(e)),
        }
    }
    Err("There are too many wallpapers with that name.".into())
}

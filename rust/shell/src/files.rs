//! The documents and folders of the person, to find them by name. The list is made when the
//! launcher opens and stays in memory: nothing about it is written to disk.

use std::{
    cmp::Reverse,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::SystemTime,
};

use drg_core::Res;

use crate::apps::{self, App, plain_text};

/// The closest to the home folder go first, so what is left out is the deepest.
const MOST: usize = 200_000;
/// With fewer letters almost everything matches.
const LETTERS: usize = 2;
/// How many of the best are asked for their date.
const DATED: usize = 300;
/// Full of files that programs make for themselves.
const SKIPPED: [&str; 2] = ["node_modules", "__pycache__"];
/// A folder with one of these inside can be made again by its program.
const MARKS: [&str; 2] = ["CACHEDIR.TAG", "pyvenv.cfg"];

struct Folder {
    path: PathBuf,
    /// From the home folder, as `plain_text` leaves it.
    plain: String,
    /// Inside a git repository: its many files go after the rest.
    code: bool,
}

struct Entry {
    folder: u32,
    name: Box<str>,
    plain: Box<str>,
}

#[derive(Default)]
pub struct Index {
    home: PathBuf,
    folders: Vec<Folder>,
    entries: Vec<Entry>,
}

impl std::fmt::Debug for Index {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Index({})", self.entries.len())
    }
}

/// A document or a folder that was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub path: PathBuf,
    pub name: String,
    /// The folder it is in: `~/Documents`.
    pub place: String,
    pub folder: bool,
}

/// What was typed, ready to compare.
struct Query {
    whole: String,
    words: Vec<String>,
}

impl Query {
    fn new(typed: &str) -> Option<Self> {
        let whole = plain_text(typed.trim());
        (whole.chars().count() >= LETTERS).then(|| Self { words: whole.split_whitespace().map(str::to_owned).collect(), whole })
    }

    /// The lowest is the best. Words can also be in the folders, but not all of them.
    fn score(&self, name: &str, folder: &str) -> Option<u8> {
        if let Some(rest) = name.strip_prefix(&self.whole) {
            return Some(if rest.is_empty() || rest.starts_with('.') { 0 } else { 1 });
        }
        let starts_a_word = |at: usize| name[..at].chars().next_back().is_some_and(|c| !c.is_alphanumeric());
        if name.contains(&self.whole) {
            return Some(if name.match_indices(&self.whole).any(|(at, _)| starts_a_word(at)) { 2 } else { 3 });
        }
        let here = self.words.iter().filter(|w| name.contains(w.as_str())).count();
        if here == 0 || self.words.len() == 1 {
            return None;
        }
        if here == self.words.len() {
            return Some(4);
        }
        self.words.iter().all(|w| name.contains(w.as_str()) || folder.contains(w.as_str())).then_some(5)
    }
}

/// Whether that is enough to look for files.
pub fn is_enough(typed: &str) -> bool {
    Query::new(typed).is_some()
}

/// Disks of other computers and the like, which may be slow or not answer.
fn far_away(mounts: &str) -> Vec<PathBuf> {
    let far = |kind: &str| kind.starts_with("fuse") || kind.starts_with("nfs") || ["cifs", "smb3", "autofs", "9p", "ceph"].contains(&kind);
    mounts
        .lines()
        .filter_map(|l| {
            let mut parts = l.split(' ').skip(1);
            let (path, kind) = (parts.next()?, parts.next()?);
            far(kind).then(|| PathBuf::from(path.replace("\\040", " ").replace("\\011", "\t").replace("\\134", "\\")))
        })
        .collect()
}

impl Index {
    pub fn of_home() -> Option<Self> {
        let home = std::env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute())?;
        let far = far_away(&fs::read_to_string("/proc/self/mounts").unwrap_or_default());
        Some(Self::look(&home, &far))
    }

    /// Level by level. Hidden files are left out, and links are not followed, except those
    /// of the home folder itself that lead out of it: Documents may be on another disk.
    fn look(home: &Path, far: &[PathBuf]) -> Self {
        let mut index = Self { home: home.to_owned(), folders: vec![Folder { path: home.to_owned(), plain: String::new(), code: false }], entries: Vec::new() };
        let real_home = fs::canonicalize(home).unwrap_or_else(|_| home.to_owned());
        let leads_out = |p: &Path| fs::canonicalize(p).is_ok_and(|to| to.is_dir() && !to.starts_with(&real_home) && !real_home.starts_with(&to));
        let mut at = 0;
        while at < index.folders.len() && index.entries.len() < MOST {
            let Folder { path, plain, code } = &index.folders[at];
            let (path, plain, mut code) = (path.clone(), plain.clone(), *code);
            let (mut entries, mut inside, mut made) = (Vec::new(), Vec::new(), false);
            for e in fs::read_dir(&path).into_iter().flatten().flatten() {
                let file = e.file_name();
                let (Some(name), Ok(kind)) = (file.to_str(), e.file_type()) else { continue };
                made |= MARKS.contains(&name);
                code |= name == ".git";
                if name.starts_with('.') || SKIPPED.contains(&name) {
                    continue;
                }
                let plain_name = plain_text(name);
                let path = e.path();
                if (kind.is_dir() || (at == 0 && kind.is_symlink() && leads_out(&path))) && !far.contains(&path) {
                    inside.push((path, format!("{plain}/{plain_name}")));
                }
                entries.push(Entry { folder: at as u32, name: name.into(), plain: plain_name.into() });
            }
            if !made {
                index.folders[at].code = code;
                index.entries.append(&mut entries);
                index.folders.extend(inside.into_iter().map(|(path, plain)| Folder { path, plain, code }));
            }
            at += 1;
        }
        index
    }

    /// The best ones first and, among equals, the last ones that changed.
    pub fn find(&self, typed: &str, most: usize) -> Vec<Found> {
        let Some(q) = Query::new(typed) else { return Vec::new() };
        let mut all: Vec<_> = self
            .entries
            .iter()
            .filter_map(|e| {
                let folder = &self.folders[e.folder as usize];
                Some((q.score(&e.plain, &folder.plain)?, folder.code, e, folder))
            })
            .collect();
        // They are in order of depth, and this keeps it.
        all.sort_by_key(|(score, code, ..)| (*score, *code));
        all.truncate(DATED);
        let mut all: Vec<_> = all
            .into_iter()
            .filter_map(|(score, code, e, folder)| {
                let path = folder.path.join(&*e.name);
                // It may have been deleted since.
                let m = fs::metadata(&path).ok()?;
                let changed = m.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                let place = folder.path.strip_prefix(&self.home).map_or_else(|_| folder.path.clone(), |p| Path::new("~").join(p));
                let place = place.to_string_lossy().trim_end_matches('/').to_owned();
                Some(((score, code, Reverse(changed)), Found { path, name: e.name.to_string(), place, folder: m.is_dir() }))
            })
            .collect();
        all.sort_by_key(|(order, _)| *order);
        all.truncate(most);
        all.into_iter().map(|(_, f)| f).collect()
    }
}

/// What a program answers, in one line.
fn answer(program: &str, args: &[&str]) -> Option<String> {
    let r = Command::new(program).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    Some(String::from_utf8(r.stdout).ok()?.lines().next()?.trim().to_owned()).filter(|s| !s.is_empty())
}

/// As `file://` addresses want it.
fn address(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().iter().fold("file://".to_owned(), |mut all, b| {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(b) {
            all.push(char::from(*b));
        } else {
            all.push_str(&format!("%{b:02X}"));
        }
        all
    })
}

impl Found {
    /// Whether it is still right after typing something else.
    pub fn matches(&self, typed: &str) -> bool {
        Query::new(typed).is_some_and(|q| q.score(&plain_text(&self.name), &plain_text(&self.place)).is_some())
    }

    /// With the program chosen for its kind. If there is none, its folder opens instead.
    pub fn open(&self, apps: &[App]) -> Res<()> {
        let path = self.path.to_string_lossy();
        if self.folder {
            return apps::start(&["thunar", &path]);
        }
        let program = |kind: &str| answer("xdg-mime", &["query", "default", kind]);
        let kind = answer("xdg-mime", &["query", "filetype", &path]).unwrap_or_default();
        // Code, notes and the like can be read by what reads plain text.
        let id = program(&kind).or_else(|| kind.starts_with("text/").then(|| program("text/plain")).flatten());
        let Some(id) = id else { return self.show() };
        match apps.iter().find(|a| a.file == id) {
            Some(a) => a.open_file(&path),
            None => apps::start(&["xdg-open", &path]),
        }
    }

    /// In its folder, already selected.
    pub fn show(&self) -> Res<()> {
        let name = "org.freedesktop.FileManager1";
        let shown = zbus::blocking::Connection::session().and_then(|bus| bus.call_method(Some(name), "/org/freedesktop/FileManager1", Some(name), "ShowItems", &(vec![address(&self.path)], "")));
        // Not selected is better than nothing.
        shown.map(drop).or_else(|_| apps::start(&["thunar", &self.path.parent().unwrap_or(&self.path).to_string_lossy()]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn finding_by_name() {
        let home = std::env::temp_dir().join(format!("drg-files-{}", std::process::id()));
        let other = home.with_extension("other");
        let put = |path: &str, age: u64| {
            let path = home.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let f = fs::File::create(path).unwrap();
            f.set_modified(SystemTime::now() - Duration::from_secs(age)).unwrap();
        };
        put("Documents/Facturas/2026/luz enero.pdf", 50);
        put("Documents/Factura vieja.pdf", 90);
        put("Documents/Factura nueva.pdf", 10);
        put("Documents/mi-factura.pdf", 1);
        put("Documents/Canci\u{f3}n.txt", 1);
        put("Documents/Cancio\u{301}n del Mac.txt", 2);
        put("Code/app/factura.rs", 1);
        put("Code/app/.git/factura", 1);
        put("Code/app/node_modules/factura.js", 1);
        put("Code/app/target/CACHEDIR.TAG", 1);
        put("Code/app/target/factura.o", 1);
        put(".hidden/factura", 1);
        put("Nas/far/factura.doc", 1);
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("presupuesto.ods"), "").unwrap();
        std::os::unix::fs::symlink(&other, home.join("Work")).unwrap();
        std::os::unix::fs::symlink("/", home.join("Code/root")).unwrap();
        std::os::unix::fs::symlink("/", home.join("everything")).unwrap();

        let index = Index::look(&home, &[home.join("Nas/far")]);
        let names = |q: &str| index.find(q, 9).into_iter().map(|f| f.name).collect::<Vec<_>>();
        // The exact name, those that start so (the newest first), and the rest.
        fs::File::open(home.join("Documents/Facturas")).unwrap().set_modified(SystemTime::now() - Duration::from_secs(99)).unwrap();
        assert_eq!(names("FACTURA"), ["factura.rs", "Factura nueva.pdf", "Factura vieja.pdf", "Facturas", "mi-factura.pdf"]);
        assert_eq!(names("factura 2026"), ["2026"]);
        assert_eq!(names("luz facturas"), ["luz enero.pdf"]);
        assert_eq!(names("enero luz"), ["luz enero.pdf"]);
        assert_eq!(names("cancion").len(), 2);
        assert!(names("f").is_empty() && names("etc").is_empty());
        // What is inside can be made again, so only the folder is there.
        assert_eq!(names("target"), ["target"]);
        let found = index.find("presu", 1).remove(0);
        assert_eq!((found.place.as_str(), found.folder), ("~/Work", false));
        assert!(found.matches("presup") && !found.matches("presx"));
        let found = index.find("2026", 1).remove(0);
        assert_eq!((found.place.as_str(), found.folder), ("~/Documents/Facturas", true));
        fs::remove_file(home.join("Documents/mi-factura.pdf")).unwrap();
        assert!(names("mi-fact").is_empty());
        fs::remove_dir_all(&home).unwrap();
        fs::remove_dir_all(&other).unwrap();
    }

    #[test]
    fn addresses_and_mounts() {
        assert_eq!(address(Path::new("/a b/ñ#1.pdf")), "file:///a%20b/%C3%B1%231.pdf");
        let far = far_away("/dev/sda1 /home btrfs rw 0 0\nnas:/x /home/a/My\\040Nas nfs4 rw 0 0\nr /home/a/drive fuse.rclone rw 0 0\n");
        assert_eq!(far, [PathBuf::from("/home/a/My Nas"), PathBuf::from("/home/a/drive")]);
    }
}

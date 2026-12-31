//! The certificates to sign and identify oneself with. They go to the profile of Firefox,
//! where AutoFirma looks for them too. NSS, which comes with Firefox, does the work.

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::SystemTime,
};

/// More files than these are not looked at.
const MOST: usize = 20;
/// How many folders inside others: `~/Downloads/papers/me.p12`.
const DEPTH: usize = 2;

#[derive(Debug, Clone, Default)]
pub struct Certificates {
    /// Those that could be loaded, the latest first.
    pub files: Vec<PathBuf>,
    /// Those that Firefox already has, by their name.
    pub loaded: Vec<String>,
    pub has_autofirma: bool,
}

/// Why it could not be loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Firefox has never been opened.
    NoProfile,
    WrongPassword,
    /// Firefox protects its own with a password.
    Protected,
    NotACertificate,
    Other,
}

fn home() -> Option<PathBuf> {
    env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute())
}

pub fn look() -> Certificates {
    let Some(home) = home() else { return Certificates::default() };
    let mut found = Vec::new();
    search(&home, DEPTH, &mut found);
    if let Some(user) = env::var_os("USER") {
        // What is plugged in.
        search(&Path::new("/run/media").join(user), DEPTH, &mut found);
    }
    found.sort_by(|a, b| b.cmp(a));
    found.truncate(MOST);
    Certificates {
        files: found.into_iter().map(|(_, f)| f).collect(),
        loaded: profile(&home).map(|p| loaded(&p)).unwrap_or_default(),
        has_autofirma: Path::new("/usr/bin/autofirma").exists(),
    }
}

fn search(dir: &Path, depth: usize, found: &mut Vec<(SystemTime, PathBuf)>) {
    for f in fs::read_dir(dir).into_iter().flatten().flatten() {
        let (path, Ok(kind)) = (f.path(), f.file_type()) else { continue };
        if f.file_name().as_encoded_bytes().starts_with(b".") {
            continue;
        }
        if kind.is_dir() && depth > 0 {
            search(&path, depth - 1, found);
        } else if kind.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("p12") || e.eq_ignore_ascii_case("pfx")) {
            found.push((f.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH), path));
        }
    }
}

/// The folder of the profile that Firefox opens.
fn profile(home: &Path) -> Option<PathBuf> {
    // The old place wins if it exists, as in Firefox.
    let config = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".config"));
    [home.join(".mozilla/firefox"), config.join("mozilla/firefox")].iter().find_map(|base| {
        let path = base.join(default_profile(&fs::read_to_string(base.join("profiles.ini")).ok()?)?);
        path.is_dir().then_some(path)
    })
}

/// The one of this installation or, without it, the one marked as such, or the first.
fn default_profile(ini: &str) -> Option<String> {
    let (mut section, mut path) = ("", None);
    let (mut installed, mut marked, mut first) = (None, None, None);
    for line in ini.lines().map(str::trim) {
        if line.starts_with('[') {
            (section, path) = (line, None);
        } else if let Some((key, value)) = line.split_once('=') {
            match key {
                "Default" if section.starts_with("[Install") => installed = installed.or(Some(value)),
                "Path" if section.starts_with("[Profile") => {
                    path = Some(value);
                    first = first.or(path);
                }
                "Default" if value == "1" => marked = path.or(marked),
                _ => {}
            }
        }
    }
    installed.or(marked).or(first).map(str::to_owned)
}

fn database(profile: &Path) -> std::ffi::OsString {
    let mut text = std::ffi::OsString::from("sql:");
    text.push(profile);
    text
}

fn loaded(profile: &Path) -> Vec<String> {
    let r = Command::new("certutil").arg("-L").arg("-d").arg(database(profile)).stdin(Stdio::null()).stderr(Stdio::null()).output();
    r.map(|r| own(&String::from_utf8_lossy(&r.stdout))).unwrap_or_default()
}

/// The ones with their private key: `certutil` marks them with a "u".
fn own(list: &str) -> Vec<String> {
    let mark = |l: &str| l.split(',').count() == 3 && l.contains('u');
    list.lines().filter_map(|l| l.trim().rsplit_once(char::is_whitespace)).filter(|(_, trust)| mark(trust)).map(|(name, _)| name.trim().to_owned()).collect()
}

/// Leaves it in Firefox. The password goes through a pipe, out of sight of other programs.
pub fn load(file: &Path, password: &str) -> Result<(), Problem> {
    let profile = home().and_then(|h| profile(&h)).ok_or(Problem::NoProfile)?;
    load_into(&profile, file, password)?;
    if Path::new("/usr/bin/autofirma").exists() {
        // It introduces itself to Firefox each time it is used, and there may have been no
        // profile until now.
        let _ = Command::new("autofirma").arg("-help").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
    Ok(())
}

fn load_into(profile: &Path, file: &Path, password: &str) -> Result<(), Problem> {
    let failed = |e: std::io::Error| {
        eprintln!("pk12util: {e}");
        Problem::Other
    };
    let mut child = Command::new("pk12util")
        .arg("-i")
        .arg(file)
        .arg("-d")
        .arg(database(profile))
        // If Firefox has a password of its own, it fails instead of asking for it.
        .args(["-k", "/dev/null", "-w", "/dev/stdin"])
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    if let Some(mut to) = child.stdin.take() {
        // If it stopped before reading it, what it says tells why.
        let _ = to.write_all(format!("{password}\n").as_bytes());
    }
    let r = child.wait_with_output().map_err(failed)?;
    if r.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&r.stderr);
    eprint!("{said}");
    Err(problem(&said))
}

fn problem(said: &str) -> Problem {
    if said.contains("Failed to authenticate") {
        Problem::Protected
    } else if said.contains("SEC_ERROR_BAD_PASSWORD") {
        Problem::WrongPassword
    } else if said.contains("SEC_ERROR_BAD_DER") {
        Problem::NotACertificate
    } else {
        Problem::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles() {
        let new = "[Profile1]\nName=default\nIsRelative=1\nPath=a.default\nDefault=1\n\n[Profile0]\nName=default-release\nPath=b.default-release\n\n[General]\nVersion=2\n\n[Install4F96D1932A9F858E]\nDefault=b.default-release\nLocked=1\n";
        assert_eq!(default_profile(new).as_deref(), Some("b.default-release"));
        assert_eq!(default_profile("[Profile0]\nPath=x\n[Profile1]\nPath=y\nDefault=1\n").as_deref(), Some("y"));
        assert_eq!(default_profile("[Profile0]\nPath=x\n").as_deref(), Some("x"));
        assert_eq!(default_profile("[General]\nVersion=2\n"), None);
    }

    #[test]
    fn only_those_with_their_key() {
        let list = "\nCertificate Nickname                                         Trust Attributes\n                                                             SSL,S/MIME,JAR/XPI\n\nAutoFirma ROOT                                               C,,  \nPÉREZ ANA - 00000000T                                        u,u,u\n";
        assert_eq!(own(list), ["PÉREZ ANA - 00000000T"]);
    }

    #[test]
    fn files_in_the_folders() {
        let home = env::temp_dir().join(format!("drg-certificates-{}", std::process::id()));
        for (dir, name) in [("Downloads/papers", "me.P12"), ("Downloads/papers/far/away", "no.p12"), (".hidden", "no.p12"), ("", "me.pfx"), ("", "me.pdf")] {
            fs::create_dir_all(home.join(dir)).unwrap();
            fs::write(home.join(dir).join(name), "").unwrap();
        }
        let mut found = Vec::new();
        search(&home, DEPTH, &mut found);
        let mut names: Vec<_> = found.iter().map(|(_, f)| f.strip_prefix(&home).unwrap().to_owned()).collect();
        names.sort();
        fs::remove_dir_all(&home).unwrap();
        assert_eq!(names, [Path::new("Downloads/papers/me.P12"), Path::new("me.pfx")]);
    }

    /// With the real tools, where they are.
    #[test]
    fn loads_one() {
        let run = |dir: &Path, program: &str, args: &[&str]| Command::new(program).args(args).current_dir(dir).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        let dir = env::temp_dir().join(format!("drg-certificate-{}", std::process::id()));
        fs::create_dir_all(dir.join("open")).unwrap();
        fs::create_dir_all(dir.join("protected")).unwrap();
        fs::write(dir.join("password"), "secret\n").unwrap();
        let ready = run(&dir, "certutil", &["-N", "-d", "sql:open", "--empty-password"])
            && run(&dir, "certutil", &["-N", "-d", "sql:protected", "-f", "password"])
            && run(&dir, "openssl", &["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-subj", "/CN=Test", "-keyout", "key", "-out", "crt", "-days", "2"])
            && run(&dir, "openssl", &["pkcs12", "-export", "-inkey", "key", "-in", "crt", "-name", "Test", "-passout", "pass:clavé 1", "-out", "me.p12"]);
        if ready {
            let (open, me) = (dir.join("open"), dir.join("me.p12"));
            assert_eq!(load_into(&open, &me, "other"), Err(Problem::WrongPassword));
            assert_eq!(load_into(&open, &dir.join("crt"), "x"), Err(Problem::NotACertificate));
            assert_eq!(loaded(&open), [""; 0]);
            assert_eq!(load_into(&open, &me, "clavé 1"), Ok(()));
            assert_eq!(loaded(&open), ["Test"]);
            assert_eq!(load_into(&dir.join("protected"), &me, "clavé 1"), Err(Problem::Protected));
        } else {
            eprintln!("skipped: certutil or openssl is missing");
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}

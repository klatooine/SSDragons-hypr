//! Game mode: everything that costs frames goes away, and comes back afterwards.

use std::{fs, process::Command, thread};

use crate::{Res, apply, at, mouse, paths::{self, Paths}, settings::Prefs};

/// While this file exists, game mode is on. Inside, the power profile there was.
fn mark(paths: &Paths) -> std::path::PathBuf {
    paths.state.join("game")
}

pub fn is_on(paths: &Paths) -> bool {
    mark(paths).is_file()
}

/// The performance profile only helps with cores to spare: on small laptops it
/// makes no difference or even makes things worse (6 cores and 12 threads, as
/// CachyOS advises).
fn deserves_performance(threads: usize) -> bool {
    threads >= 12
}

fn profile(args: &[&str]) -> Option<String> {
    let r = Command::new("powerprofilesctl").args(args).output().ok().filter(|r| r.status.success())?;
    Some(String::from_utf8_lossy(&r.stdout).trim().to_owned())
}

pub fn set(paths: &Paths, on: bool) -> Res<()> {
    if on == is_on(paths) {
        return Ok(());
    }
    if on {
        let threads = thread::available_parallelism().map_or(1, usize::from);
        let before = if deserves_performance(threads) { profile(&["get"]) } else { None };
        paths::write_file(&mark(paths), before.as_deref().unwrap_or_default())?;
        if before.is_some() {
            profile(&["set", "performance"]);
        }
    } else {
        let before = fs::read_to_string(mark(paths)).unwrap_or_default();
        at(&mark(paths), fs::remove_file(mark(paths)))?;
        if !before.is_empty() {
            profile(&["set", &before]);
        }
    }
    let all = apply::apply(paths);
    if let Err(e) = Prefs::load(paths).map(|p| mouse::game(paths, &p, on)).and_then(|r| Ok(r?)) {
        eprintln!("{e}");
    }
    all
}

/// A game that was running when the power went leaves the mark behind.
pub fn forget(paths: &Paths) {
    let _ = fs::remove_file(mark(paths));
}

#[cfg(test)]
mod tests {
    #[test]
    fn small_laptops_keep_their_profile() {
        assert!(!super::deserves_performance(8));
        assert!(super::deserves_performance(12));
    }
}

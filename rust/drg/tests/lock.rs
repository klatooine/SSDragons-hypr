//! `drg lock` with a pretend drg-lock and hyprlock: the computer is never left open.

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use tempfile::TempDir;

/// One by one: a program still open for writing by another test cannot be started.
static ALONE: Mutex<()> = Mutex::new(());

/// A folder with the two programs, each doing what it is told after writing down that it started.
fn computer(ours: &str, other: &str) -> TempDir {
    let d = tempfile::tempdir().unwrap();
    for (name, what) in [("drg-lock", ours), ("hyprlock", other)] {
        let f = d.path().join(name);
        fs::write(&f, format!("#!/bin/sh\necho {name} \"$@\" >>\"$CALLS\"\n{what}\n")).unwrap();
        fs::set_permissions(&f, fs::Permissions::from_mode(0o755)).unwrap();
    }
    d
}

fn lock(d: &Path, session: &str) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_drg"));
    c.args(["lock", "--screensaver"]).env("HOME", d).env("XDG_RUNTIME_DIR", d).env("WAYLAND_DISPLAY", session);
    c.env("PATH", format!("{}:/usr/bin:/bin", d.display())).env("CALLS", d.join("calls")).stderr(Stdio::null());
    c
}

fn calls(d: &Path) -> Vec<String> {
    fs::read_to_string(d.join("calls")).unwrap_or_default().lines().map(str::to_owned).collect()
}

/// Waits until that many have started.
fn started(d: &Path, n: usize) {
    let from = Instant::now();
    while calls(d).len() < n {
        assert!(from.elapsed() < Duration::from_secs(10), "only {:?}", calls(d));
        thread::sleep(Duration::from_millis(5));
    }
}

fn ends_well(mut c: Child) -> bool {
    c.wait().unwrap().success()
}

#[test]
fn the_other_one_steps_in() {
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let d = computer("exit 0", "exit 0");
    assert!(lock(d.path(), "wayland-1").status().unwrap().success());
    assert_eq!(calls(d.path()), ["drg-lock --screensaver"]);

    let d = computer("exit 1", "exit 0");
    assert!(lock(d.path(), "wayland-1").status().unwrap().success());
    assert_eq!(calls(d.path()), ["drg-lock --screensaver", "hyprlock"]);

    let d = computer("exit 1", "exit 1");
    assert!(!lock(d.path(), "wayland-1").status().unwrap().success());
}

#[test]
fn one_at_a_time_in_each_session() {
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    const UNTIL_TOLD: &str = "while [ ! -e \"$HOME/open\" ]; do sleep 0.01; done";
    let d = computer(UNTIL_TOLD, "exit 1");
    let all: Vec<Child> = (0..8).map(|_| lock(d.path(), "wayland-1").spawn().unwrap()).collect();
    started(d.path(), 1);
    // The lock of somebody else, or of another session, is not ours.
    let other = lock(d.path(), "wayland-2").spawn().unwrap();
    started(d.path(), 2);
    thread::sleep(Duration::from_millis(200));
    assert_eq!(calls(d.path()).len(), 2);
    // hypr/gestures.lua reads there which process holds it: those that came later leave it alone.
    let holder = fs::read_to_string(d.path().join("drg/lock-wayland-1")).unwrap();
    assert_eq!(fs::read_to_string(format!("/proc/{holder}/comm")).unwrap(), "drg\n");
    fs::write(d.path().join("open"), "").unwrap();
    assert!(all.into_iter().all(ends_well) && ends_well(other));
    // Once open, it can be locked again.
    assert!(lock(d.path(), "wayland-1").status().unwrap().success());
    assert_eq!(calls(d.path()).len(), 3);
}

#[test]
fn the_turn_lasts_as_long_as_the_lock() {
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let d = computer("while [ ! -e \"$HOME/open\" ]; do sleep 0.01; done; echo gone >>\"$CALLS\"", "exit 1");
    let mut first = lock(d.path(), "wayland-1").spawn().unwrap();
    started(d.path(), 1);
    // Only `drg` dies: the screen is still locked, and a second one would be the invisible one.
    first.kill().unwrap();
    first.wait().unwrap();
    assert!(lock(d.path(), "wayland-1").status().unwrap().success());
    assert_eq!(calls(d.path()).len(), 1);
    fs::write(d.path().join("open"), "").unwrap();
    started(d.path(), 2);
}

#[test]
fn it_locks_even_without_a_place_for_the_turn() {
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let d = computer("exit 0", "exit 1");
    assert!(lock(d.path(), "wayland-1").env("XDG_RUNTIME_DIR", "/proc/nowhere").status().unwrap().success());
    assert!(lock(d.path(), "wayland-1").env_remove("XDG_RUNTIME_DIR").status().unwrap().success());
    assert_eq!(calls(d.path()).len(), 2);
}

//! The theme and wallpaper drawn at random on each boot.

use std::{fs, io::Read, path::Path};

use crate::{
    Res, at,
    paths::{self, Paths},
    settings::{self, OnBoot, Prefs},
    theme, wallpapers,
};

/// One other than the current one, if there is more than one.
fn other(count: usize, current: Option<usize>, seed: u64) -> Option<usize> {
    let pick = |n: usize| usize::try_from(seed % n as u64).unwrap_or(0);
    match (count, current) {
        (0, _) => None,
        (1, _) => Some(0),
        (n, None) => Some(pick(n)),
        (n, Some(c)) => {
            let i = pick(n - 1);
            Some(if i >= c { i + 1 } else { i })
        }
    }
}

fn seed() -> Res<u64> {
    let (path, mut b) = (Path::new("/dev/urandom"), [0; 8]);
    at(path, fs::File::open(path).and_then(|mut f| f.read_exact(&mut b)))?;
    Ok(u64::from_ne_bytes(b))
}

/// Draws whatever the settings leave to chance and saves it. Returns whether
/// anything changed. It does not check if it was already done on this boot.
pub fn draw(paths: &Paths, mut die: impl FnMut() -> Res<u64>) -> Res<bool> {
    let prefs = Prefs::load(paths)?;
    let (themes, _) = theme::all(paths)?;
    let before = themes.iter().position(|t| t.id == prefs.theme);
    let index = match prefs.boot_theme {
        OnBoot::Fixed => before.or((!themes.is_empty()).then_some(0)),
        OnBoot::Random => {
            // Only among those that take part. With none, the one that was there stays.
            let some: Vec<usize> = (0..themes.len()).filter(|n| prefs.rotates(&themes[*n])).collect();
            let at = before.and_then(|b| some.iter().position(|n| *n == b));
            other(some.len(), at, die()?).map(|n| some[n]).or(before)
        }
    };
    let Some(theme) = index.and_then(|i| themes.get(i)) else { return Ok(false) };
    if index != before {
        settings::update(paths, &["theme"], theme.id.as_str())?;
    }
    if prefs.boot_wallpaper == OnBoot::Random {
        let list = wallpapers::of(theme);
        let shown = wallpapers::current(theme, &prefs).and_then(|w| list.iter().position(|x| *x == w));
        // With a new theme any of its wallpapers will do; otherwise, a different one.
        let shown = if index == before { shown } else { None };
        if let Some(i) = other(list.len(), shown, die()?) {
            settings::update(paths, &["wallpapers", &theme.id], list[i].file.as_str())?;
        }
    }
    Ok(prefs.boot_theme == OnBoot::Random || prefs.boot_wallpaper == OnBoot::Random)
}

/// The desktop calls it when it starts. It only draws the first time after
/// booting: logging out and back in changes nothing.
pub fn once(paths: &Paths) -> Res<bool> {
    let path = Path::new("/proc/sys/kernel/random/boot_id");
    let boot = at(path, fs::read_to_string(path))?;
    let mark = paths.state.join("boot");
    if fs::read_to_string(&mark).is_ok_and(|m| m == boot) {
        return Ok(false);
    }
    let changed = draw(paths, seed)?;
    paths::write_file(&mark, &boot)?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::other;

    #[test]
    fn never_repeats_and_reaches_all() {
        assert_eq!(other(0, None, 9), None);
        assert_eq!(other(1, Some(0), 9), Some(0));
        for current in 0..4 {
            let mut seen: Vec<_> = (0..30).filter_map(|s| other(4, Some(current), s)).collect();
            seen.sort_unstable();
            seen.dedup();
            let expected: Vec<_> = (0..4).filter(|i| *i != current).collect();
            assert_eq!(seen, expected);
        }
    }
}

//! The lists to choose from: keyboard layouts and time zones.

use std::{
    fs,
    process::{Command, Stdio},
};

use drg_core::{Failure, Res};

/// Each keyboard layout XKB knows: `es`, "Spanish".
pub fn layouts() -> Vec<(String, String)> {
    let list = ["/usr/share/xkeyboard-config-2/rules/evdev.lst", "/usr/share/X11/xkb/rules/evdev.lst"].iter().find_map(|f| fs::read_to_string(f).ok());
    parse_layouts(&list.unwrap_or_default())
}

fn parse_layouts(list: &str) -> Vec<(String, String)> {
    let section = list.lines().skip_while(|l| l.trim() != "! layout").skip(1).take_while(|l| !l.starts_with('!'));
    let mut all: Vec<_> = section.filter_map(|l| l.trim().split_once(char::is_whitespace)).filter(|(code, _)| *code != "custom").map(|(code, name)| (code.to_owned(), name.trim().to_owned())).collect();
    all.sort_by(|a, b| a.1.cmp(&b.1));
    all
}

/// `Europe/Madrid`...
pub fn zones() -> Vec<String> {
    let r = Command::new("timedatectl").arg("list-timezones").stdin(Stdio::null()).stderr(Stdio::null()).output();
    r.map(|r| String::from_utf8_lossy(&r.stdout).lines().map(str::to_owned).collect()).unwrap_or_default()
}

pub fn zone() -> Option<String> {
    let link = fs::read_link("/etc/localtime").ok()?;
    Some(link.to_str()?.split_once("zoneinfo/")?.1.to_owned())
}

pub fn set_zone(name: &str) -> Res<()> {
    let r = Command::new("timedatectl").args(["set-timezone", "--", name]).stdin(Stdio::null()).output().map_err(|e| Failure(e.to_string()))?;
    if r.status.success() { Ok(()) } else { Err(Failure(String::from_utf8_lossy(&r.stderr).lines().next().unwrap_or("timedatectl").to_owned())) }
}

/// Whether it has what was typed, whatever the case and the separators.
pub fn matches(text: &str, typed: &str) -> bool {
    let plain = |s: &str| s.to_lowercase().replace(['_', '/', '-'], " ");
    let text = plain(text);
    plain(typed).split_whitespace().all(|word| text.contains(word))
}

#[cfg(test)]
mod tests {
    use super::{matches, parse_layouts};

    #[test]
    fn layouts_and_search() {
        let all = parse_layouts("! model\n  pc105 Generic\n\n! layout\n  us              English (US)\n  es              Spanish\n  custom          A user-defined custom Layout\n\n! variant\n  chr us: Cherokee\n");
        assert_eq!(all, [("us".into(), "English (US)".into()), ("es".into(), "Spanish".to_owned())]);
        assert!(matches("America/Argentina/Buenos_Aires", "buenos ai") && matches("Europe/Madrid", "") && !matches("Europe/Madrid", "lisbon"));
    }
}

//! What a new terminal says: the dragon and the computer, with as much of both as fits.

use std::{
    io::Write,
    os::unix::process::CommandExt,
    process::{Command, Stdio},
};

use serde_json::{Value, json};

use crate::{
    Failure, Res,
    i18n::{t, tr},
    paths::{self, Paths},
    theme::{Color, Theme},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// The file in art/dragon, and whether it goes above the text and not beside it.
    pub dragon: Option<(&'static str, bool)>,
    /// All there is to say, or only the main things.
    pub full: bool,
}

/// Measured: the dragons are 64x22, 39x14 and 27x10; the text takes 58 columns, and 44 the short one.
pub fn choose(columns: u16, rows: u16) -> Layout {
    let short = |dragon| Layout { dragon, full: false };
    match (columns, rows) {
        (128.., 26..) => Layout { dragon: Some(("large", false)), full: true },
        (86.., 16..) => short(Some(("medium", false))),
        (74.., 16..) => short(Some(("small", false))),
        (44.., 32..) => short(Some(("medium", true))),
        (30.., 28..) => short(Some(("small", true))),
        _ => short(None),
    }
}

/// What is told about the computer, as fastfetch wants it asked.
fn modules(theme: &Theme, full: bool) -> Vec<Value> {
    let line = |kind: &str, key: &str, format: &str| json!({ "type": kind, "key": key, "format": format });
    let plain = |kind: &str, key: &str| json!({ "type": kind, "key": key });
    let mut all = Vec::new();
    all.push(json!({ "type": "custom", "key": t("Desktop"), "format": crate::NAME }));
    all.push(line("os", t("System"), "{pretty-name}"));
    if full {
        all.push(line("host", t("Machine"), "{name}"));
    }
    all.push(line("kernel", t("Kernel"), "{release}"));
    all.push(line("uptime", t("Running for"), "{?days}{days} d {?}{hours} h {minutes} min"));
    all.push(plain("packages", t("Packages")));
    if full {
        all.push(plain("shell", t("Shell")));
        all.push(line("display", t("Screen"), "{width}x{height}, {refresh-rate} Hz"));
        all.push(line("wm", t("Windows"), "{pretty-name} {version}"));
    }
    all.push(json!({ "type": "custom", "key": t("Theme"), "format": tr(&theme.title) }));
    if full {
        all.push(json!({ "type": "custom", "key": t("Font"), "format": theme.fonts.mono }));
    }
    all.push(line("cpu", t("Processor"), "{name}"));
    all.push(line("gpu", t("Graphics"), "{name}"));
    let used = "{used} / {total} ({percentage})";
    all.push(line("memory", t("Memory"), used));
    all.push(json!({ "type": "disk", "key": t("Disk"), "folders": "/", "format": "{size-used} / {size-total} ({size-percentage})" }));
    all.push(line("battery", t("Battery"), "{capacity}"));
    all
}

/// The settings of fastfetch for this theme.
fn config(theme: &Theme, full: bool) -> String {
    let c = &theme.colors;
    let rgb = |c: Color| format!("38;2;{};{};{}", c.r, c.g, c.b);
    let mut all: Vec<Value> = vec![json!({ "type": "title", "color": { "user": rgb(c.accent), "at": rgb(c.muted), "host": rgb(c.accent) } }), json!("separator")];
    all.extend(modules(theme, full));
    if full {
        all.push(json!("break"));
        all.push(json!({ "type": "colors", "symbol": "circle" }));
    }
    let dark = Color { r: c.accent.r / 5 * 3, g: c.accent.g / 5 * 3, b: c.accent.b / 5 * 3, a: 0xff };
    let light = |a: u8, b: u8| a / 2 + b / 2;
    let light = Color { r: light(c.accent.r, c.text.r), g: light(c.accent.g, c.text.g), b: light(c.accent.b, c.text.b), a: 0xff };
    json!({
        "logo": { "color": { "1": rgb(dark), "2": rgb(c.accent), "3": rgb(light), "4": rgb(c.second) }, "padding": { "left": 1, "right": 3 } },
        "display": { "separator": "  ", "color": { "keys": rgb(c.accent), "output": rgb(c.text), "separator": rgb(c.line) }, "key": { "width": 14 } },
        "modules": all,
    })
    .to_string()
}

fn file(full: bool) -> &'static str {
    if full { "hello-full.json" } else { "hello-short.json" }
}

pub fn write(paths: &Paths, theme: &Theme) -> Res<()> {
    for full in [true, false] {
        paths::write_file(&paths.state.join(file(full)), &config(theme, full))?;
    }
    Ok(())
}

/// The same, as names and values, for what is not a terminal. Empty without fastfetch.
pub fn about(theme: &Theme) -> Vec<(String, String)> {
    // The shell would be the program that asks.
    let all: Vec<Value> = modules(theme, true).into_iter().filter(|m| m["type"] != "shell").collect();
    let config = json!({ "logo": null, "display": { "separator": "\t", "pipe": true }, "modules": all }).to_string();
    let answer = || {
        let mut asks = Command::new("fastfetch").args(["--config", "-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        asks.stdin.take()?.write_all(config.as_bytes()).ok()?;
        Some(asks.wait_with_output().ok()?.stdout)
    };
    let text = answer().unwrap_or_default();
    String::from_utf8_lossy(&text).lines().filter_map(|l| l.split_once('\t')).map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())).collect()
}

/// Says it and ends. Only comes back if something fails.
pub fn say(paths: &Paths) -> Res<()> {
    let size = rustix::termios::tcgetwinsize(std::io::stdout()).map_err(|_| Failure::from("This only makes sense in a terminal."))?;
    let layout = choose(size.ws_col, size.ws_row);
    let mut fastfetch = Command::new("fastfetch");
    fastfetch.arg("--config").arg(paths.state.join(file(layout.full)));
    match layout.dragon {
        Some((name, above)) => {
            fastfetch.args(["--logo-type", "file", "--logo"]).arg(paths.repo.join("art/dragon").join(name).with_extension("txt"));
            fastfetch.args(["--logo-position", if above { "top" } else { "left" }]);
        }
        None => {
            fastfetch.args(["--logo", "none"]);
        }
    }
    Err(Failure(format!("Cannot open fastfetch: {}", fastfetch.exec())))
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use super::{Layout, choose};

    /// Columns and rows of a dragon, without its color marks.
    fn size(name: &str) -> (usize, usize) {
        let text = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../art/dragon").join(name).with_extension("txt")).unwrap();
        let wide = text.lines().map(|l| l.chars().count() - 2 * l.matches('$').count()).max().unwrap();
        (wide, text.lines().count())
    }

    #[test]
    fn everything_fits_at_any_size() {
        for columns in 10..220_u16 {
            for rows in 5..70_u16 {
                let Layout { dragon, full } = choose(columns, rows);
                let text = if full { 58 } else { 41 };
                let Some((name, above)) = dragon else { continue };
                let (wide, high) = size(name);
                let room = (usize::from(columns), usize::from(rows));
                let need = if above { (wide + 1, high + 13) } else { (wide + 4 + text, high) };
                assert!(need.0 <= room.0 && need.1 < room.1, "{name} in {columns}x{rows}");
            }
        }
        assert_eq!(choose(181, 47).dragon, Some(("large", false)));
        assert_eq!(choose(87, 47).dragon, Some(("medium", false)));
        assert_eq!(choose(58, 47).dragon, Some(("medium", true)));
    }
}

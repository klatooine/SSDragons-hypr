//! Screenshots, the text inside them and recordings of the screen.

use std::{
    env, fs,
    io::Write,
    os::unix::process::ExitStatusExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    thread,
    time::Duration,
};

use jiff::Zoned;
use serde_json::Value;

use crate::{
    Failure, Res,
    apply::{self, run_quiet, socket_path, tell},
    i18n::t,
    paths::{self, Paths},
    theme::Theme,
};

/// What is being recorded, for the bar: the process, when it began and the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recording {
    pid: u32,
    pub since: i64,
    file: PathBuf,
}

fn mark() -> Res<PathBuf> {
    Ok(socket_path("recording")?.with_extension("txt"))
}

/// The recording in progress, if there is one.
pub fn recording() -> Option<Recording> {
    let text = fs::read_to_string(mark().ok()?).ok()?;
    let mut parts = text.trim_end().splitn(3, ' ');
    let r = Recording { pid: parts.next()?.parse().ok()?, since: parts.next()?.parse().ok()?, file: parts.next()?.into() };
    // It may have died without cleaning up.
    fs::read_to_string(format!("/proc/{}/comm", r.pid)).is_ok_and(|c| c.trim() == "wf-recorder").then_some(r)
}

fn output(program: &str, args: &[&str]) -> Res<Vec<u8>> {
    let r = Command::new(program).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().map_err(|e| Failure(format!("Cannot open {program}: {e}")))?;
    if r.status.success() { Ok(r.stdout) } else { Err(Failure(format!("{program} failed."))) }
}

fn hyprland(what: &str) -> Res<Value> {
    serde_json::from_slice(&output("hyprctl", &["-j", what])?).map_err(|e| Failure(e.to_string()))
}

/// Left, top, right and bottom.
type Rect = [i64; 4];

fn size([x, y, right, bottom]: &Rect) -> i64 {
    (right - x) * (bottom - y)
}

fn meet(a: &Rect, b: &Rect) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// What is left of `a` around `b`.
fn around(a: Rect, b: &Rect) -> Vec<Rect> {
    if !meet(&a, b) {
        return vec![a];
    }
    let [x, y, right, bottom] = a;
    let (top, low) = (y.max(b[1]), bottom.min(b[3]));
    let parts = [[x, y, right, top], [x, low, right, bottom], [x, top, b[0], low], [b[2], top, right, low]];
    parts.into_iter().filter(|p| p[0] < p[2] && p[1] < p[3]).collect()
}

fn geometry([x, y, right, bottom]: &Rect) -> String {
    format!("{x},{y} {}x{}", right - x, bottom - y)
}

/// The windows in view, for slurp: where each one can be chosen and, after it, all of it.
fn windows(monitors: &Value, clients: &Value) -> String {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let (mut normal, mut special) = (vec![], vec![]);
    for m in list(monitors) {
        normal.extend(m["activeWorkspace"]["id"].as_i64());
        // 0 is none.
        special.extend(m["specialWorkspace"]["id"].as_i64().filter(|id| *id != 0));
    }
    let mut seen = vec![];
    for (n, w) in list(clients).iter().enumerate() {
        let place = w["workspace"]["id"].as_i64().unwrap_or_default();
        let above = special.contains(&place);
        if w["mapped"] != true || w["hidden"] == true || !(above || normal.contains(&place)) {
            continue;
        }
        let at = |what: &str, i: usize| w[what][i].as_i64();
        let (Some(x), Some(y), Some(wide), Some(high)) = (at("at", 0), at("at", 1), at("size", 0), at("size", 1)) else { continue };
        // What is in front: Hyprland lists them from the back to the front.
        let front = (above, w["fullscreen"].as_i64().unwrap_or_default() > 0, w["floating"] == true, n);
        seen.push((front, [x, y, x + wide, y + high]));
    }
    let mut lines = String::new();
    for (front, all) in &seen {
        let over: Vec<&Rect> = seen.iter().filter(|(other, o)| other > front && meet(o, all)).map(|(_, o)| o).collect();
        // slurp takes the smallest one under the pointer, even if it is behind: then, only what
        // can be seen of it counts.
        let mut parts = vec![*all];
        if over.iter().any(|o| size(o) >= size(all)) {
            for o in over {
                parts = parts.into_iter().flat_map(|p| around(p, o)).collect();
            }
        }
        for p in parts {
            lines += &format!("{} {}\n", geometry(&p), geometry(all));
        }
    }
    lines
}

/// The shortcut for the space bar in hypr/shortcuts.lua ends slurp with this signal, SIGUSR1.
const SWITCH: i32 = 10;

/// What is chosen with the mouse: an area or, after the space bar, a window, and back.
/// `None`: Esc. With `whole`, a click chooses a whole screen.
fn pick(theme: &Theme, whole: bool) -> Option<String> {
    let mut of_windows = false;
    let chosen = loop {
        match slurp(theme, whole, of_windows) {
            Ok(r) if r.status.signal() == Some(SWITCH) => of_windows = !of_windows,
            r => break r.ok().filter(|r| r.status.success()),
        }
    };
    run_quiet("hyprctl", &["dispatch", "hl.dsp.submap('reset')"]);
    let area = String::from_utf8(chosen?.stdout).ok()?.trim().to_owned();
    // A click without drawing anything is a single point.
    (!area.is_empty() && !area.ends_with(" 1x1")).then_some(area)
}

fn slurp(theme: &Theme, whole: bool, of_windows: bool) -> Res<Output> {
    let (veil, line) = (format!("{}66", theme.colors.window.hex()), format!("{}ff", theme.colors.accent.hex()));
    let mut args = vec!["-d", "-b", &veil, "-B", &veil, "-c", &line, "-w", "2"];
    let mut boxes = String::new();
    if of_windows {
        args.extend(["-r", "-f", "%l"]);
        boxes = windows(&hyprland("monitors")?, &hyprland("clients")?);
    } else if whole {
        args.push("-o");
    }
    let bad = |e: std::io::Error| Failure(format!("slurp: {e}"));
    let mut child = Command::new("slurp").args(&args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(bad)?;
    // Each time, and only once slurp is there: with nobody to tell, the space bar leaves the submap.
    run_quiet("hyprctl", &["dispatch", "hl.dsp.submap('drg-capture')"]);
    if let Some(mut to) = child.stdin.take() {
        // It fails if it was ended meanwhile, and that is seen below.
        let _ = to.write_all(boxes.as_bytes());
    }
    child.wait_with_output().map_err(bad)
}

fn screen() -> Res<String> {
    let all = hyprland("monitors")?;
    let focused = all.as_array().and_then(|a| a.iter().find(|m| m["focused"] == true)).and_then(|m| m["name"].as_str());
    focused.map(str::to_owned).ok_or_else(|| "There is no screen.".into())
}

fn window() -> Option<String> {
    let w = hyprland("activewindow").ok()?;
    let n = |what: &str, i: usize| w[what][i].as_i64();
    Some(format!("{},{} {}x{}", n("at", 0)?, n("at", 1)?, n("size", 0)?, n("size", 1)?))
}

/// A new file inside the folder of pictures or videos of the person.
fn new_file(kind: &str, other: &str, folder: &str, name: &str, extension: &str) -> Res<PathBuf> {
    let base = output("xdg-user-dir", &[kind]).ok().and_then(|o| String::from_utf8(o).ok()).map(|s| PathBuf::from(s.trim())).filter(|p| p.is_absolute());
    let base = base.or_else(|| Some(Path::new(&env::var_os("HOME")?).join(other))).ok_or("HOME is not set.")?;
    let dir = base.join(folder);
    crate::at(&dir, fs::create_dir_all(&dir))?;
    let base = format!("{name}-{}", Zoned::now().strftime("%Y-%m-%d_%H-%M-%S"));
    // Two in the same second, both are kept.
    let names = std::iter::once(format!("{base}.{extension}")).chain((2..100).map(|n| format!("{base}-{n}.{extension}")));
    names.map(|n| dir.join(n)).find(|f| !f.exists()).ok_or_else(|| "There are too many captures at once.".into())
}

fn grim(args: &[&str], file: &str) -> Res<Vec<u8>> {
    let mut all = args.to_vec();
    all.push(file);
    output("grim", &all)
}

fn pipe(program: &str, args: &[&str], input: &[u8]) -> Res<Vec<u8>> {
    let bad = |e: std::io::Error| Failure(format!("{program}: {e}"));
    let mut child = Command::new(program).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(bad)?;
    if let Some(mut to) = child.stdin.take() {
        to.write_all(input).map_err(bad)?;
    }
    let r = child.wait_with_output().map_err(bad)?;
    if r.status.success() { Ok(r.stdout) } else { Err(Failure(format!("{program} failed."))) }
}

fn copy(kind: &str, what: &[u8]) -> Res<()> {
    // It stays behind serving the clipboard: its output cannot be waited for.
    let mut child = Command::new("wl-copy").args(["--type", kind]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| Failure(format!("wl-copy: {e}")))?;
    if let Some(mut to) = child.stdin.take() {
        to.write_all(what).map_err(|e| Failure(format!("wl-copy: {e}")))?;
    }
    let _ = child.wait();
    Ok(())
}

/// Says it and, if a click does something, waits a while for it.
fn clicked(title: &str, body: &str, can_click: bool) -> bool {
    let mut c = Command::new("timeout");
    c.args(["600", "notify-send", "--app-name", t("Capture")]);
    if can_click {
        c.args(["--action", "default=Open"]);
    }
    let answer = c.args(["--", title, body]).stdin(Stdio::null()).stderr(Stdio::null()).output();
    answer.is_ok_and(|a| a.stdout.starts_with(b"default"))
}

/// The same, with a file to open.
fn say(title: &str, body: &str, on_click: Option<(&str, &Path)>) {
    if clicked(title, body, on_click.is_some())
        && let Some((program, file)) = on_click
    {
        let mut c = Command::new(program);
        if program == "swappy" {
            c.arg("-f");
        }
        let _ = c.arg(file).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
}

fn save_picture(args: &[&str]) -> Res<()> {
    let file = new_file("PICTURES", "Pictures", "Screenshots", "screenshot", "png")?;
    grim(args, &file.to_string_lossy())?;
    copy("image/png", &crate::at(&file, fs::read(&file))?)?;
    say(t("Screenshot saved and copied"), t("Click to draw on it."), Some(("swappy", &file)));
    Ok(())
}

/// Only to the clipboard, without a file.
fn copy_picture(area: &str) -> Res<()> {
    let picture = grim(&["-g", area], "-")?;
    copy("image/png", &picture)?;
    if clicked(t("Screenshot copied"), t("Click to draw on it."), true) { draw(&picture) } else { Ok(()) }
}

fn draw(picture: &[u8]) -> Res<()> {
    pipe("swappy", &["-f", "-"], picture).map(drop)
}

/// Letters are easier to read in a big picture.
fn text(area: &str) -> Res<()> {
    let picture = grim(&["-s", "3", "-g", area], "-")?;
    let found = pipe("tesseract", &["-", "-", "-l", "spa+eng"], &picture)?;
    let found = String::from_utf8_lossy(&found).trim().to_owned();
    if found.is_empty() {
        say(t("There is no text there"), "", None);
        return Ok(());
    }
    copy("text/plain;charset=utf-8", found.as_bytes())?;
    say(t("Text copied"), &found.chars().take(160).collect::<String>(), None);
    Ok(())
}

fn stop(r: &Recording) -> Res<()> {
    // As with Ctrl + C: it finishes the file.
    run_quiet("kill", &["-INT", &r.pid.to_string()]);
    for _ in 0..100 {
        if recording().is_none() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

fn record(theme: &Theme) -> Res<()> {
    let Some(area) = pick(theme, true) else { return Ok(()) };
    let file = new_file("VIDEOS", "Videos", "Recordings", "recording", "mp4")?;
    // The sound of the computer, never the microphone.
    let sound = output("pactl", &["get-default-sink"]).ok().and_then(|o| String::from_utf8(o).ok()).map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    let mut c = Command::new("wf-recorder");
    c.args(["--geometry", &area, "--framerate", "30", "--codec", "libx264", "--pixel-format", "yuv420p"]);
    // This format only takes even sizes.
    c.args(["--codec-param", "preset=veryfast", "--codec-param", "crf=23", "--filter", "scale=trunc(iw/2)*2:trunc(ih/2)*2"]);
    if let Some(s) = sound {
        c.arg(format!("--audio={s}.monitor"));
    }
    let mut child = c.arg("--file").arg(&file).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| Failure(format!("Cannot open wf-recorder: {e}")))?;
    let since = jiff::Timestamp::now().as_second();
    let mark = mark()?;
    paths::write_file(&mark, &format!("{} {since} {}\n", child.id(), file.display()))?;
    let _ = tell("shell", "recording");
    let ended = child.wait();
    let _ = fs::remove_file(&mark);
    let _ = tell("shell", "recording");
    if !ended.is_ok_and(|e| e.success()) || !fs::metadata(&file).is_ok_and(|m| m.len() > 0) {
        say(t("The recording failed"), "", None);
        return Err("wf-recorder failed.".into());
    }
    say(t("Recording saved"), &file.file_name().unwrap_or_default().to_string_lossy(), Some(("xdg-open", &file)));
    Ok(())
}

pub fn run(paths: &Paths, what: &str) -> Res<()> {
    if what == "record" && let Some(r) = recording() {
        return stop(&r);
    }
    let (_, theme, _) = apply::load(paths)?;
    match what {
        "area" => pick(&theme, false).map_or(Ok(()), |a| save_picture(&["-g", &a])),
        "copy" => pick(&theme, false).map_or(Ok(()), |a| copy_picture(&a)),
        "screen" => save_picture(&["-o", &screen()?]),
        "window" => window().map_or(Ok(()), |a| save_picture(&["-g", &a])),
        "text" => pick(&theme, false).map_or(Ok(()), |a| text(&a)),
        "record" => record(&theme),
        "annotate" => {
            let Some(area) = pick(&theme, false) else { return Ok(()) };
            draw(&grim(&["-g", &area], "-")?)
        }
        _ => Err("It can be copy, area, screen, window, annotate, text or record.".into()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::windows;

    #[test]
    fn only_the_windows_in_view() {
        let window = |place: i64, at: [i64; 2], size: [i64; 2], floating: bool, fullscreen: i64| json!({ "mapped": true, "hidden": false, "workspace": { "id": place }, "at": at, "size": size, "floating": floating, "fullscreen": fullscreen });
        let monitors = json!([{ "activeWorkspace": { "id": 1 }, "specialWorkspace": { "id": 0 } }]);
        let small = window(1, [20, 20], [50, 50], true, 0);
        let other = window(2, [0, 0], [10, 10], false, 0);

        let all = json!([small, window(1, [0, 0], [100, 100], false, 0), other]);
        assert_eq!(windows(&monitors, &all), "20,20 50x50 20,20 50x50\n0,0 100x100 0,0 100x100\n", "floating is in front; the other workspace is not in view");

        let all = json!([small, window(1, [10, 10], [80, 80], true, 0)]);
        assert_eq!(windows(&monitors, &all), "10,10 80x80 10,10 80x80\n", "a covered one cannot be chosen");

        let all = json!([window(1, [0, 0], [50, 100], false, 0), window(1, [30, 20], [90, 60], true, 0)]);
        let parts = "0,0 50x20 0,0 50x100\n0,80 50x20 0,0 50x100\n0,20 30x60 0,0 50x100\n30,20 90x60 30,20 90x60\n";
        assert_eq!(windows(&monitors, &all), parts, "a smaller one behind, only where it can be seen");

        let all = json!([small, window(1, [0, 0], [100, 100], false, 2)]);
        assert_eq!(windows(&monitors, &all), "0,0 100x100 0,0 100x100\n", "full screen");

        let monitors = json!([{ "activeWorkspace": { "id": 1 }, "specialWorkspace": { "id": -99 } }]);
        let all = json!([window(-99, [0, 0], [60, 60], false, 0), window(1, [0, 0], [50, 50], true, 0)]);
        assert_eq!(windows(&monitors, &all), "0,0 60x60 0,0 60x60\n", "the hidden workspace, in view, is in front");
    }
}

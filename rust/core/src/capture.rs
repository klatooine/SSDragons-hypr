//! Screenshots, the text inside them and recordings of the screen.

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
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

/// The area drawn with the mouse. `None`: Esc. With `whole`, a click chooses a whole screen.
fn pick(theme: &Theme, whole: bool) -> Option<String> {
    let (veil, line) = (format!("{}66", theme.colors.window.hex()), format!("{}ff", theme.colors.accent.hex()));
    let mut args = vec!["-d", "-b", &veil, "-c", &line, "-w", "2"];
    if whole {
        args.push("-o");
    }
    let area = String::from_utf8(output("slurp", &args).ok()?).ok()?.trim().to_owned();
    (!area.is_empty()).then_some(area)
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

/// Says it and, if there is something to open, waits a while for a click.
fn say(title: &str, body: &str, on_click: Option<(&str, &Path)>) {
    let mut c = Command::new("timeout");
    c.args(["600", "notify-send", "--app-name", t("Capture")]);
    if on_click.is_some() {
        c.args(["--action", "default=Open"]);
    }
    let answer = c.args(["--", title, body]).stdin(Stdio::null()).stderr(Stdio::null()).output();
    if let (Some((program, file)), Ok(a)) = (on_click, answer)
        && a.stdout.starts_with(b"default")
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
        "screen" => save_picture(&["-o", &screen()?]),
        "window" => window().map_or(Ok(()), |a| save_picture(&["-g", &a])),
        "text" => pick(&theme, false).map_or(Ok(()), |a| text(&a)),
        "record" => record(&theme),
        "annotate" => {
            let Some(area) = pick(&theme, false) else { return Ok(()) };
            let picture = grim(&["-g", &area], "-")?;
            pipe("swappy", &["-f", "-"], &picture).map(|_| ())
        }
        _ => Err("It can be area, screen, window, annotate, text or record.".into()),
    }
}

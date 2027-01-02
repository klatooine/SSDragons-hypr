//! `drg device`: the devices that drg knows, and how to add one that is missing.

use std::{env, fs, path::Path, process::{Command, Stdio}};

use drg_core::{
    Failure, Res,
    apply::{run_quiet, tell},
    devices::{self, Id},
    headset::{self, Config},
    lights::{self, Glow},
    mouse,
    paths::{Paths, write_file},
    settings::{self as prefs, Prefs},
};

/// Only until the computer restarts.
const TRYING: &str = "/run/udev/rules.d/72-drg-try.rules";
const GUIDE: &str = "https://github.com/klatooine/SSDragons-hypr/blob/main/devices/README.md";

pub fn run(paths: &Paths, args: &[&str]) -> Res<()> {
    match args {
        [] => list(paths),
        ["report"] => report(paths)?,
        ["try", file] => try_it(paths, Path::new(file))?,
        ["forget", name] => {
            let name = Path::new(name).file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let file = KINDS.map(|k| devices::private(paths, k).join(format!("{name}.toml"))).into_iter().find(|f| f.exists());
            let file = file.ok_or_else(|| Failure(format!("\"{name}\" is not one of those being tried.")))?;
            fs::remove_file(&file).map_err(|e| Failure(format!("{}: {e}", file.display())))?;
            let _ = tell("shell", "reload");
        }
        // For the installer.
        ["rules"] => {
            let paths = Paths { data: "/nonexistent".into(), ..paths.clone() };
            let ((mice, wrong), (headsets, wrong_too)) = (mouse::models(&paths), headset::models(&paths));
            for e in wrong.into_iter().chain(wrong_too) {
                eprintln!("{e}");
            }
            let all: Vec<Device> = mice.into_iter().map(Device::Mouse).chain(headsets.into_iter().map(Device::Headset)).collect();
            print!("{}", rules(&all));
        }
        // What the two above do as root.
        ["ask", node] => print!("{}", write(&mouse::report(node)?)),
        ["allow", file] => allow(Path::new(file))?,
        _ => return Err("It is drg device, drg device report, drg device try <file> or drg device forget <name>.".into()),
    }
    Ok(())
}

const KINDS: [&str; 2] = ["mice", "headsets"];

enum Device {
    Mouse(mouse::Model),
    Headset(headset::Model),
}

impl Device {
    /// Its name, that of its file and its numbers.
    fn about(&self) -> (&str, &str, Vec<Id>) {
        match self {
            Self::Mouse(m) => (&m.name, &m.id, m.ids().collect()),
            Self::Headset(h) => (&h.name, &h.id, h.ids.clone()),
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Mouse(_) => KINDS[0],
            Self::Headset(_) => KINDS[1],
        }
    }
}

fn rules(all: &[Device]) -> String {
    devices::rules(&all.iter().map(|d| d.about()).map(|(name, _, ids)| (name, ids)).collect::<Vec<_>>())
}

fn list(paths: &Paths) {
    let line = |here: bool, id: &str, name: &str, ids: Vec<Id>, tested: bool| {
        let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
        println!("{} {id:<26} {name:<30} {}{}", if here { "*" } else { " " }, ids.join(", "), if tested { "" } else { "  not tried with a real one yet" });
    };
    let (mice, mut wrong) = mouse::models(paths);
    let here = mouse::look(paths).map(|(m, _)| m.id);
    for m in mice {
        line(here.as_ref() == Some(&m.id), &m.id, &m.name, m.ids().collect(), m.tested);
    }
    let (headsets, more) = headset::models(paths);
    wrong.extend(more);
    let plugged = headset::plugged();
    for h in headsets {
        let here = h.ids.iter().any(|i| plugged.iter().any(|p| p.ends_with(&i.to_string())));
        line(here, &h.id, &h.name, h.ids, h.tested);
    }
    for e in wrong {
        eprintln!("{e}");
    }
    if !mouse::unknown(paths).is_empty() {
        println!("\nThere is a device here without a file. If it is a mouse, \"drg device report\" writes it.");
    }
}

/// This program again, as root.
fn as_root(args: &[&str]) -> Res<Command> {
    let me = env::current_exe().map_err(|e| Failure(e.to_string()))?;
    let mut c = Command::new("sudo");
    c.arg("--").arg(me).arg("device").args(args);
    Ok(c)
}

/// The answers first, and after a line with dashes the file: both in one go, to ask for the
/// password once.
const BETWEEN: &str = "\n----\n";

fn write(r: &mouse::Report) -> String {
    format!("{}{BETWEEN}{}{BETWEEN}{}", r.id(), r.toml(), r.answers)
}

fn report(paths: &Paths) -> Res<()> {
    let nodes = mouse::unknown(paths);
    if nodes.is_empty() {
        return Err(Failure(format!("There is no mouse here that is missing and that speaks a language drg knows. {GUIDE} says what can be done for the others.")));
    }
    println!("This only asks the mouse what it is and what it can do. It changes nothing.\nReading it needs your password, because keyboards use the same kind of file. Keep the mouse moving.");
    let mut last = None;
    for node in nodes {
        let out = as_root(&["ask", &node])?.stdin(Stdio::inherit()).stderr(Stdio::piped()).output().map_err(|e| Failure(format!("sudo: {e}")))?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let mut parts = text.splitn(3, BETWEEN);
        let (true, Some(id), Some(toml), Some(answers)) = (out.status.success(), parts.next(), parts.next(), parts.next()) else {
            last = Some(String::from_utf8_lossy(&out.stderr).trim().to_owned());
            continue;
        };
        // The name comes from the mouse: letters, figures and dashes, as `Report::id` makes it.
        if !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err("The mouse gave a name that makes no sense.".into());
        }
        for (end, text) in [("toml", toml), ("answers", answers)] {
            let file = format!("{id}.{end}");
            if Path::new(&file).exists() {
                return Err(Failure(format!("{file} is already in this folder. Move it away first.")));
            }
            write_file(Path::new(&file), text)?;
            println!("Written: {file}");
        }
        match mouse::Model::parse(id, toml) {
            Ok(_) => println!("\nNow \"drg device try {id}.toml\", and change its DPI in Settings, Devices, Mouse.\nIf it works, put tested = true in the file and send both: {GUIDE}"),
            Err(e) => println!("\nIt cannot be used yet: {e}\nSend both files anyway: {GUIDE}"),
        }
        return Ok(());
    }
    Err(Failure(last.filter(|l| !l.is_empty()).unwrap_or_else(|| "None of them is a mouse.".into())))
}

fn read(file: &Path) -> Res<Device> {
    let text = fs::read_to_string(file).map_err(|e| Failure(format!("{}: {e}", file.display())))?;
    let id = file.file_stem().unwrap_or_default().to_string_lossy();
    match mouse::Model::parse(&id, &text) {
        Ok(m) => Ok(Device::Mouse(m)),
        // What is wrong with it, as what it looks like.
        Err(as_mouse) => headset::Model::parse(&id, &text).map(Device::Headset).map_err(|e| if text.lines().any(|l| l.starts_with("ids")) { e } else { as_mouse }),
    }
}

fn try_it(paths: &Paths, file: &Path) -> Res<()> {
    let device = read(file)?;
    let (name, id, _) = device.about();
    let to = devices::private(paths, device.kind()).join(format!("{id}.toml"));
    let text = fs::read_to_string(file).map_err(|e| Failure(e.to_string()))?;
    if fs::canonicalize(file).ok() != fs::canonicalize(&to).ok() || !to.exists() {
        write_file(&to, &text)?;
    }
    let full = fs::canonicalize(&to).map_err(|e| Failure(e.to_string()))?;
    println!("It needs your password to let this computer talk to the {name}, until it restarts.");
    if !as_root(&["allow", &full.to_string_lossy()])?.status().is_ok_and(|s| s.success()) {
        return Err("There is no permission for it.".into());
    }
    let _ = tell("shell", "reload");
    let what = if device.kind() == KINDS[0] { "drg mouse" } else { "drg headset" };
    println!("Done. \"{what}\" says how it is, and \"drg device forget {id}\" stops using that file.");
    Ok(())
}

/// As root. Whatever the file says, only the numbers of a mouse get here.
fn allow(file: &Path) -> Res<()> {
    write_file(Path::new(TRYING), &rules(&[read(file)?]))?;
    run_quiet("udevadm", &["control", "--reload"]);
    run_quiet("udevadm", &["trigger", "--action=change", "--subsystem-match=hidraw", "--settle"]);
    Ok(())
}

/// `drg headset`: the settings are those of ssct, and the bar takes care of the rest.
pub fn headset(paths: &Paths, args: &[&str]) -> Res<()> {
    let change = |how: &dyn Fn(&mut Config)| Config::change(paths, how).map(|_| ());
    match args {
        [] => {
            let none = "There is no headset here that drg knows. Those that it knows: \"drg device\".";
            let mut link = headset::open(&headset::models(paths).0).ok_or(none)??;
            let s = link.look()?;
            println!("{}{}", s.name, if link.is_program() { ", through HeadsetControl" } else { "" });
            match s.battery {
                Some(b) => println!("{b}%{}", if s.charging { ", charging" } else { "" }),
                None => println!("{}", if s.on { "on" } else { "off" }),
            }
            if let Some(d) = s.dial {
                println!("ChatMix: {d} of 128");
            }
            return Ok(());
        }
        ["voice", how] => {
            let level = match *how {
                "off" => 0,
                "low" => 48,
                "medium" => 80,
                "high" => 128,
                _ => return Err("It is off, low, medium or high.".into()),
            };
            change(&|c| c.sidetone = Some(level))?;
        }
        ["off-after", n] => {
            let n = n.parse().ok().filter(|n| *n <= 90).ok_or("It goes from 0, never, to 90 minutes.")?;
            change(&|c| c.inactive_minutes = Some(n))?;
        }
        ["equalizer", which] => {
            let n = ["flat", "bass", "focus", "smiley"].iter().position(|p| p == which).ok_or("It is flat, bass, focus or smiley.")?;
            change(&|c| c.eq_preset = Some(n as u8))?;
        }
        _ => return Err("It is drg headset, or voice, off-after or equalizer after it.".into()),
    }
    // The bar is the one that tells the headset, now and each time that it turns on.
    tell("shell", "headset-changed").map_err(|_| Failure("Saved, but the bar is not running, and it is the one that tells the headset.".into()))
}

pub fn lights(paths: &Paths, args: &[&str]) -> Res<()> {
    match args {
        [] => {
            let a = Prefs::load(paths)?;
            println!("{}, at {}%", a.lights.word(), a.lights_brightness);
            if !lights::is_installed() {
                return Err("OpenRGB is not installed: tick it in \"drg install\".".into());
            }
            let parts = lights::parts().ok_or("The service of the lights does not answer: systemctl status drg-lights")?;
            for p in &parts {
                println!("{}: {}", p.name, a.light_parts.get(&p.name).map_or_else(|| "like the rest".to_owned(), |g| g.word()));
                for z in &p.zones {
                    println!("  {}: {}{}", z.name, z.count, if z.is_open() { format!(", from {} to {}", z.least, z.most) } else { String::new() });
                }
            }
            return Ok(());
        }
        ["brightness", n] => {
            let n: u8 = n.trim_end_matches('%').parse().ok().filter(|n| (5..=100).contains(n)).ok_or("It goes from 5 to 100.")?;
            prefs::update(paths, &["lights_brightness"], i64::from(n))?;
        }
        ["rest", part] => drop(prefs::set_light_part(paths, part, None)?),
        [how] => drop(prefs::update(paths, &["lights"], Glow::try_from((*how).to_owned()).map_err(Failure)?.word())?),
        [how, part] => drop(prefs::set_light_part(paths, part, Some(Glow::try_from((*how).to_owned()).map_err(Failure)?))?),
        _ => return Err("It is drg lights, or theme, off, a color such as \"#22dcf5\", rest or brightness after it.".into()),
    }
    let _ = tell("shell", "reload");
    Ok(())
}

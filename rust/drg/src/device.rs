//! `drg device`: the devices that drg knows, and how to add one that is missing.

use std::{env, fs, path::Path, process::{Command, Stdio}};

use drg_core::{
    Failure, Res,
    apply::{run_quiet, tell},
    devices, mouse,
    paths::{Paths, write_file},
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
            let file = devices::private(paths, "mice").join(format!("{name}.toml"));
            fs::remove_file(&file).map_err(|e| Failure(format!("{}: {e}", file.display())))?;
            let _ = tell("shell", "reload");
        }
        // For the installer.
        ["rules"] => {
            let (all, wrong) = mouse::models(&Paths { data: "/nonexistent".into(), ..paths.clone() });
            for e in wrong {
                eprintln!("{e}");
            }
            print!("{}", rules(&all));
        }
        // What the two above do as root.
        ["ask", node] => print!("{}", write(&mouse::report(node)?)),
        ["allow", file] => allow(Path::new(file))?,
        _ => return Err("It is drg device, drg device report, drg device try <file> or drg device forget <name>.".into()),
    }
    Ok(())
}

fn rules(all: &[mouse::Model]) -> String {
    devices::rules(&all.iter().map(|m| (m.name.as_str(), m.ids().collect())).collect::<Vec<_>>())
}

fn list(paths: &Paths) {
    let (all, wrong) = mouse::models(paths);
    let here = mouse::look(paths).map(|(m, _)| m.id);
    for m in all {
        let ids: Vec<String> = m.ids().map(|i| i.to_string()).collect();
        println!("{} {:<22} {:<32} {}{}", if here.as_ref() == Some(&m.id) { "*" } else { " " }, m.id, m.name, ids.join(", "), if m.tested { "" } else { "  not tried with a real one yet" });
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

fn read(file: &Path) -> Res<mouse::Model> {
    let text = fs::read_to_string(file).map_err(|e| Failure(format!("{}: {e}", file.display())))?;
    mouse::Model::parse(&file.file_stem().unwrap_or_default().to_string_lossy(), &text)
}

fn try_it(paths: &Paths, file: &Path) -> Res<()> {
    let model = read(file)?;
    let to = devices::private(paths, "mice").join(format!("{}.toml", model.id));
    let text = fs::read_to_string(file).map_err(|e| Failure(e.to_string()))?;
    if fs::canonicalize(file).ok() != fs::canonicalize(&to).ok() || !to.exists() {
        write_file(&to, &text)?;
    }
    let full = fs::canonicalize(&to).map_err(|e| Failure(e.to_string()))?;
    println!("It needs your password to let this computer talk to the {}, until it restarts.", model.name);
    if !as_root(&["allow", &full.to_string_lossy()])?.status().is_ok_and(|s| s.success()) {
        return Err("There is no permission for it.".into());
    }
    let _ = tell("shell", "reload");
    println!("Done. \"drg mouse\" says how it is, and \"drg device forget {}\" stops using that file.", model.id);
    Ok(())
}

/// As root. Whatever the file says, only the numbers of a mouse get here.
fn allow(file: &Path) -> Res<()> {
    write_file(Path::new(TRYING), &rules(&[read(file)?]))?;
    run_quiet("udevadm", &["control", "--reload"]);
    run_quiet("udevadm", &["trigger", "--action=change", "--subsystem-match=hidraw", "--settle"]);
    Ok(())
}

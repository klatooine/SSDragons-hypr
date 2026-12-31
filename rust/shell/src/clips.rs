//! What was copied, kept by cliphist.

use std::{
    io::Write,
    process::{Command, Stdio},
};

use drg_core::{Failure, Res, i18n::tf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    line: String,
    pub text: String,
    pub picture: bool,
}

pub fn all() -> Vec<Clip> {
    let Ok(r) = Command::new("cliphist").arg("list").stderr(Stdio::null()).output() else { return Vec::new() };
    parse(&String::from_utf8_lossy(&r.stdout))
}

fn parse(s: &str) -> Vec<Clip> {
    s.lines()
        .filter_map(|l| {
            let (n, t) = l.split_once('\t')?;
            n.parse::<u64>().ok()?;
            let picture = t.starts_with("[[ binary data ");
            let text = if picture { tf("Picture, {}", &[&t.trim_start_matches("[[ binary data ").trim_end_matches(" ]]")]) } else { t.chars().filter(|c| !c.is_control()).take(120).collect() };
            Some(Clip { line: l.to_owned(), text, picture })
        })
        .take(200)
        .collect()
}

fn pipe_to(program: &str, args: &[&str], input: &[u8], want_output: bool) -> Res<Vec<u8>> {
    let bad = |e: std::io::Error| Failure(format!("{program}: {e}"));
    let out = if want_output { Stdio::piped() } else { Stdio::null() };
    let mut h = Command::new(program).args(args).stdin(Stdio::piped()).stdout(out).stderr(Stdio::null()).spawn().map_err(bad)?;
    h.stdin.take().expect("it was asked for").write_all(input).map_err(bad)?;
    Ok(h.wait_with_output().map_err(bad)?.stdout)
}

/// Makes it ready to paste again.
pub fn restore(c: &Clip) -> Res<()> {
    let data = pipe_to("cliphist", &["decode"], c.line.as_bytes(), true)?;
    pipe_to("wl-copy", &[], &data, false).map(drop)
}

pub fn delete(c: &Clip) -> Res<()> {
    pipe_to("cliphist", &["delete"], c.line.as_bytes(), false).map(drop)
}

#[cfg(test)]
mod tests {
    #[test]
    fn list() {
        let v = super::parse("12\thello\tthere\n11\t[[ binary data 32 KiB png 640x480 ]]\njunk\n");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].text, "hellothere");
        assert!(v[1].picture && v[1].text == "Picture, 32 KiB png 640x480");
    }
}

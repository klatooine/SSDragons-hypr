//! The firewall, ufw, through system/firewall.sh. Looking asks for no password; changing it does.

use std::{path::Path, process::Command};

const HELPER: &str = "/usr/local/lib/drg/firewall.sh";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum State {
    /// It could not be found out.
    #[default]
    Unknown,
    /// Not installed, or drg never set it up.
    Missing,
    /// Somebody else's, by its name.
    Other(String),
    Off,
    On,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Firewall {
    pub state: State,
    pub ssh: bool,
    pub steam: bool,
    /// Opened from here, for the local network: `8080/tcp`, `8000:8010/udp`.
    pub ports: Vec<String>,
    /// Those that somebody gave by hand, as ufw writes them.
    pub others: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failed {
    /// The password was not given.
    NotAllowed,
    /// The kernel was just updated: it will be on after a restart.
    Restart,
    Other,
}

pub fn look() -> Firewall {
    if !Path::new(HELPER).exists() {
        return Firewall { state: State::Missing, ..Firewall::default() };
    }
    match Command::new("pkexec").args([HELPER, "show"]).output() {
        Ok(o) if o.status.success() => parse(&String::from_utf8_lossy(&o.stdout)),
        Ok(o) => {
            eprintln!("{}", String::from_utf8_lossy(&o.stderr).trim());
            Firewall::default()
        }
        Err(e) => {
            eprintln!("pkexec: {e}");
            Firewall::default()
        }
    }
}

fn parse(text: &str) -> Firewall {
    let mut lines = text.lines();
    let state = match lines.next().unwrap_or_default().split_once(' ') {
        Some(("other", name)) => State::Other(name.to_owned()),
        _ if text.starts_with("on") => State::On,
        _ if text.starts_with("off") => State::Off,
        _ if text.starts_with("missing") => State::Missing,
        _ => State::Unknown,
    };
    let mut f = Firewall { state, ..Firewall::default() };
    for rule in lines {
        match rule.rsplit_once(" comment '").map(|(_, c)| c.trim_end_matches('\'')) {
            // What drg itself needs.
            Some("drg") => {}
            Some("drg: ssh") => f.ssh = true,
            Some("drg: steam") => f.steam = true,
            Some(c) if c.starts_with("drg: ") => {
                let port = c["drg: ".len()..].to_owned();
                if !f.ports.contains(&port) {
                    f.ports.push(port);
                }
            }
            _ => f.others.push(rule.to_owned()),
        }
    }
    f
}

/// What there is to say to firewall.sh to go from one to the other.
pub fn steps(now: &Firewall, wish: &Firewall) -> Vec<String> {
    let mut all = Vec::new();
    for (name, a, b) in [("ssh", now.ssh, wish.ssh), ("steam", now.steam, wish.steam)] {
        if a != b {
            all.push(format!("{}{name}", if b { '+' } else { '-' }));
        }
    }
    let gone = |a: &[String], b: &[String]| -> Vec<String> { a.iter().filter(|x| !b.contains(x)).cloned().collect() };
    all.extend(gone(&now.ports, &wish.ports).iter().map(|p| format!("-{p}")));
    all.extend(gone(&wish.ports, &now.ports).iter().map(|p| format!("+{p}")));
    all.extend(gone(&now.others, &wish.others).iter().map(|r| format!("-{r}")));
    if now.state != wish.state {
        all.push(if wish.state == State::On { "on" } else { "off" }.to_owned());
    }
    all
}

pub fn change(steps: &[String]) -> Result<(), Failed> {
    let o = Command::new("pkexec").args([HELPER, "change"]).args(steps).output().map_err(|e| {
        eprintln!("pkexec: {e}");
        Failed::Other
    })?;
    if !o.status.success() {
        eprintln!("{}", String::from_utf8_lossy(&o.stderr).trim());
    }
    match o.status.code() {
        Some(0) => Ok(()),
        Some(3) => Err(Failed::Restart),
        Some(126 | 127) => Err(Failed::NotAllowed),
        _ => Err(Failed::Other),
    }
}

/// `8080` or `8000-8010`, as somebody types it, as ufw wants it.
pub fn port(typed: &str) -> Option<String> {
    let number = |s: &str| s.trim().parse::<u16>().ok().filter(|n| *n > 0);
    match typed.split_once(['-', ':']) {
        None => number(typed).map(|n| n.to_string()),
        Some((a, b)) => {
            let (a, b) = (number(a)?, number(b)?);
            (a < b).then(|| format!("{a}:{b}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = "on
ufw allow in on wt0 comment 'drg'
ufw allow 22/tcp comment 'drg: ssh'
ufw allow from 10.0.0.0/8 to any port 8080 proto tcp comment 'drg: 8080/tcp'
ufw allow from 192.168.0.0/16 to any port 8080 proto tcp comment 'drg: 8080/tcp'
ufw allow 'Nginx Full'
ufw deny 23 comment 'mine'
";

    #[test]
    fn reads_the_rules() {
        let f = parse(RULES);
        assert_eq!((&f.state, f.ssh, f.steam), (&State::On, true, false));
        assert_eq!(f.ports, ["8080/tcp"]);
        assert_eq!(f.others, ["ufw allow 'Nginx Full'", "ufw deny 23 comment 'mine'"]);
        assert_eq!((parse("other firewalld\n").state, parse("off\n").state, parse("missing\n").state), (State::Other("firewalld".into()), State::Off, State::Missing));
    }

    #[test]
    fn says_only_what_changes() {
        let now = parse(RULES);
        assert!(steps(&now, &now).is_empty());
        let wish = Firewall { state: State::Off, ssh: false, steam: true, ports: vec!["53:54/udp".into()], others: vec![now.others[0].clone()] };
        assert_eq!(steps(&now, &wish), ["-ssh", "+steam", "-8080/tcp", "+53:54/udp", "-ufw deny 23 comment 'mine'", "off"]);
    }

    #[test]
    fn ports() {
        assert_eq!((port(" 8080 "), port("8000-8010"), port("8000:8010")), (Some("8080".into()), Some("8000:8010".into()), Some("8000:8010".into())));
        assert!(["", "0", "70000", "x", "9-8", "5-5", "1-2-3", "80/tcp"].iter().all(|p| port(p).is_none()));
    }
}

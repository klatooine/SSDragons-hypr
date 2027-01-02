//! The printers: those added to CUPS, through its own commands, and those that are around.
//! CUPS lets whoever can use sudo change them without a password.

use std::{
    collections::HashSet,
    fs,
    io::Write,
    process::{Command, Output, Stdio},
    thread,
    time::Duration,
};

use drg_core::{
    Failure, apply,
    i18n::t,
    paths::{self, Paths},
    testpage,
};
use iced::futures::Stream;
use serde_json::Value;

use crate::feeds::worker;

/// For the ones that this can't add on its own: another driver, or by its address.
pub const MORE: &str = "/usr/bin/system-config-printer";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Printers {
    /// CUPS is installed and answers.
    pub there: bool,
    pub added: Vec<Queue>,
    pub around: Vec<Found>,
    /// The slow ways of looking have not finished yet.
    pub looking: bool,
}

/// One that can be printed on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Queue {
    /// The one CUPS uses.
    pub id: String,
    pub name: String,
    pub location: String,
    pub is_default: bool,
    pub state: State,
    pub trouble: Option<Trouble>,
    /// What waits to be printed.
    pub waiting: usize,
    uri: String,
    /// CUPS made it up to print once, and it goes away by itself.
    passing: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Ready,
    Printing,
    Paused,
}

/// What a printer complains about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    Away,
    Jam,
    Paper,
    Open,
    NoInk,
    LowInk,
}

/// One that has not been added.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    /// Where it is or, if it does not say, its model.
    pub about: String,
    pub uri: String,
    pub cable: bool,
    /// As the drivers know it.
    model: String,
    /// It speaks IPP, so it probably needs no driver.
    ipp: bool,
    /// Its name and its addresses in the network.
    hosts: Vec<String>,
    /// Where it listens there, `:631/ipp/print`. A computer may share several.
    door: String,
}

/// Why something could not be done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failed {
    NotAllowed,
    NoAnswer,
    NoDriver,
    Other,
}

fn run(program: &str, args: &[&str]) -> Option<Output> {
    // Without a language, the words are always the same.
    Command::new(program).args(args).env("LC_ALL", "C.UTF-8").stdin(Stdio::null()).output().ok()
}

fn said(program: &str, args: &[&str]) -> String {
    run(program, args).map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

// ── Those that are added ──

/// What is asked about each one. `lpoptions` would tell, but for one with the name of a
/// printer that is around it answers about that one.
const QUESTION: &str = "{
  OPERATION Get-Printer-Attributes
  GROUP operation-attributes-tag
  ATTR charset attributes-charset utf-8
  ATTR naturalLanguage attributes-natural-language en
  ATTR uri printer-uri $uri
  ATTR keyword requested-attributes printer-name,printer-info,printer-location,printer-state,printer-state-reasons,printer-is-accepting-jobs,printer-is-temporary,queued-job-count,device-uri
}";

/// `None`: CUPS is not there.
pub fn added() -> Option<Vec<Queue>> {
    Some(queues()?.into_iter().filter(|q| !q.passing).collect())
}

fn queues() -> Option<Vec<Queue>> {
    // Asking starts it, if nobody had printed yet.
    if !said("lpstat", &["-r"]).contains("is running") {
        return None;
    }
    let (devices, default) = (said("lpstat", &["-v"]), default());
    let mut all: Vec<Queue> = devices.lines().filter_map(|l| Some(l.strip_prefix("device for ")?.split_once(": ")?.0)).filter_map(|id| from_json(&ask(id)?, default.as_deref())).collect();
    all.sort_by_key(|q| q.name.to_lowercase());
    Some(all)
}

/// One by one: with several in an answer, `ipptool` forgets what goes between them.
fn ask(id: &str) -> Option<Vec<u8>> {
    let mut asks = Command::new("ipptool").args(["-j", &format!("ipp://localhost/printers/{}", encode(id)), "/dev/stdin"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let _ = asks.stdin.take()?.write_all(QUESTION.as_bytes());
    Some(asks.wait_with_output().ok()?.stdout)
}

fn default() -> Option<String> {
    said("lpstat", &["-d"]).trim().strip_prefix("system default destination: ").map(str::to_owned)
}

/// From what `ipptool -j` tells.
fn from_json(text: &[u8], default: Option<&str>) -> Option<Queue> {
    let groups: Vec<Value> = serde_json::from_slice(text).ok()?;
    let g = groups.iter().find(|g| g["printer-name"].is_string())?;
    let get = |key: &str| g[key].as_str().unwrap_or_default().to_owned();
    let (id, info) = (get("printer-name"), get("printer-info"));
    // One reason alone does not come in a list.
    let reasons = g["printer-state-reasons"].as_array().map_or_else(|| get("printer-state-reasons"), |all| all.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(","));
    Some(Queue {
        name: if info.is_empty() { id.clone() } else { info },
        location: get("printer-location"),
        is_default: default == Some(id.as_str()),
        state: match (g["printer-state"].as_u64(), g["printer-is-accepting-jobs"].as_bool()) {
            (Some(5), _) | (_, Some(false)) => State::Paused,
            (Some(4), _) => State::Printing,
            _ => State::Ready,
        },
        trouble: trouble(&reasons),
        waiting: g["queued-job-count"].as_u64().unwrap_or(0) as usize,
        uri: get("device-uri"),
        passing: g["printer-is-temporary"] == true,
        id,
    })
}

fn trouble(reasons: &str) -> Option<Trouble> {
    let has = |words: &[&str]| words.iter().any(|w| reasons.contains(w));
    Some(match () {
        () if has(&["offline", "timed-out", "shutdown"]) => Trouble::Away,
        () if has(&["media-jam"]) => Trouble::Jam,
        () if has(&["media-empty", "media-needed"]) => Trouble::Paper,
        () if has(&["door-open", "cover-open", "interlock-open"]) => Trouble::Open,
        () if has(&["toner-empty", "marker-supply-empty", "marker-supply-missing"]) => Trouble::NoInk,
        () if has(&["toner-low", "marker-supply-low"]) => Trouble::LowInk,
        () => return None,
    })
}

// ── Those that are around ──

/// The printers of today, which say over Avahi that they are there. It takes a second.
fn announced() -> Vec<Found> {
    let mut all = Vec::new();
    // With both, the first one: CUPS turns on the encryption by itself.
    for kind in ["_ipp._tcp", "_ipps._tcp"] {
        from_avahi(&said("avahi-browse", &["-rptk", kind]), kind, &mut all);
    }
    let own = fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    // What this computer shares is already here. One with a cable (ipp-usb) is not that.
    all.retain(|(p, path)| !(path.starts_with("printers/") && p.hosts.iter().any(|h| h.eq_ignore_ascii_case(&format!("{}.local", own.trim())))));
    all.into_iter().map(|(p, _)| p).collect()
}

/// Adds the ones of `avahi-browse -rp`, each with the path where it listens.
fn from_avahi(text: &str, kind: &str, all: &mut Vec<(Found, String)>) {
    for line in text.lines().filter(|l| l.starts_with("=;")) {
        // The last field may have more of those inside.
        let f: Vec<&str> = line.splitn(10, ';').collect();
        let [_, interface, _, name, _, domain, host, address, port, txt] = f[..] else { continue };
        let name = unescape(name);
        let hosts = [host.to_owned(), address.to_owned()];
        // Once for each network, and for each version of IP.
        if let Some((p, _)) = all.iter_mut().find(|(p, _)| p.name == name) {
            p.hosts.extend(hosts);
            p.cable |= interface == "lo";
            continue;
        }
        let get = |key: &str| txt.split("\" \"").map(|w| w.trim_matches('"')).find_map(|w| w.split_once('=').filter(|(k, _)| k.eq_ignore_ascii_case(key))).map(|(_, v)| v.trim().to_owned()).unwrap_or_default();
        let model = match (get("ty"), get("usb_MFG"), get("usb_MDL")) {
            (ty, ..) if !ty.is_empty() => ty,
            (_, maker, model) => format!("{maker} {model}").trim().to_owned(),
        };
        let note = get("note");
        let about = if note.is_empty() && !name.contains(&model) { model.clone() } else { note };
        let uri = format!("dnssd://{}.{kind}.{domain}/", encode(&name));
        let path = get("rp");
        all.push((Found { about, uri, cable: interface == "lo", model, ipp: true, hosts: hosts.into(), door: format!(":{port}/{path}"), name }, path));
    }
}

/// Avahi writes what is not a letter as `\032`, in decimal, or after a `\`.
fn unescape(text: &str) -> String {
    let mut out = Vec::new();
    let mut rest = text.as_bytes();
    while let [first, more @ ..] = rest {
        rest = more;
        if *first != b'\\' {
            out.push(*first);
            continue;
        }
        let digits = more.get(..3).and_then(|d| std::str::from_utf8(d).ok()).and_then(|d| d.parse::<u8>().ok());
        if let Some(n) = digits {
            out.push(n);
            rest = &more[3..];
        } else if let [c, more @ ..] = more {
            out.push(*c);
            rest = more;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn encode(name: &str) -> String {
    name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

fn decode(text: &str) -> String {
    let mut out = Vec::new();
    let mut rest = text.as_bytes();
    while let [first, more @ ..] = rest {
        rest = more;
        let code = (*first == b'%').then(|| more.get(..2).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())).flatten();
        out.push(code.unwrap_or(*first));
        if code.is_some() {
            rest = &more[2..];
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The rest: with a cable, or older ones of the network. It asks the whole network and waits,
/// so it takes from four to fifteen seconds.
fn searched() -> Vec<Found> {
    from_cups(&said("lpinfo", &["-l", "-v"]))
}

fn from_cups(text: &str) -> Vec<Found> {
    let mut all = Vec::new();
    for device in text.split("Device: ").skip(1) {
        let get = |key: &str| device.lines().find_map(|l| l.trim_start().strip_prefix(key)?.trim_start().strip_prefix('=')).unwrap_or_default().trim();
        let uri = get("uri");
        // Without an address it is a way to print, not a printer. A serial port does not know
        // whether there is something at the other end.
        let Some((scheme, address)) = uri.split_once(":/") else { continue };
        // The fax is not to print, and `driverless` repeats what Avahi says.
        if scheme == "serial" || uri.contains("._fax-ipp.") || (scheme.starts_with("ipp") && address.contains("._ipp")) {
            continue;
        }
        let known = |s: &str| if s == "Unknown" { String::new() } else { s.to_owned() };
        let model = known(get("make-and-model"));
        if model.is_empty() && scheme != "dnssd" {
            continue;
        }
        let info = known(get("info"));
        let name = if scheme == "dnssd" || model.is_empty() { info } else { model.clone() };
        let location = get("location");
        let about = if location.is_empty() && !name.contains(&model) { model.clone() } else { location.to_owned() };
        let host = address.trim_start_matches('/').split(['/', ':', '?']).next().unwrap_or_default().to_owned();
        let cable = get("class") == "direct";
        all.push(Found { name, about, uri: uri.to_owned(), cable, model, ipp: false, hosts: if cable || scheme == "dnssd" { vec![] } else { vec![host] }, door: String::new() });
    }
    all
}

/// Each one once, and none of those that are already added.
fn sort_out(announced: &[Found], searched: &[Found], added: &[Queue]) -> Vec<Found> {
    let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let mut all: Vec<Found> = announced.to_vec();
    for p in searched {
        // The same one, by another way: its name, its address or, with the cable, its model.
        let same = |o: &Found| {
            let cable = p.cable && o.cable && !p.model.is_empty() && (plain(&o.model).contains(&plain(&p.model)) || plain(&p.model).contains(&plain(&o.model)));
            o.uri == p.uri || (p.uri.starts_with("dnssd:") && o.name == p.name) || cable || p.hosts.iter().any(|h| o.hosts.contains(h))
        };
        if !all.iter().any(same) {
            all.push(p.clone());
        }
    }
    all.retain(|p| !added.iter().any(|q| is_that(q, p)));
    all.sort_by_key(|p| p.name.to_lowercase());
    all
}

/// Whether that queue prints there.
fn is_that(q: &Queue, p: &Found) -> bool {
    let Some((scheme, address)) = q.uri.split_once("://") else { return q.uri == p.uri };
    match scheme {
        "dnssd" => address.split_once("._").is_some_and(|(name, _)| decode(name) == p.name),
        "usb" => q.uri == p.uri,
        _ => {
            let (at, path) = address.split_once('/').unwrap_or((address, ""));
            let (host, port) = at.rsplit_once(':').filter(|(_, port)| port.bytes().all(|b| b.is_ascii_digit())).unwrap_or((at, "631"));
            // Its name in the network goes as an address too.
            let named = decode(host).split_once("._").is_some_and(|(name, _)| name == p.name);
            let there = p.hosts.iter().any(|h| h.eq_ignore_ascii_case(host.trim_matches(['[', ']'])));
            // With another way of printing, the door is another one.
            let door = !scheme.starts_with("ipp") || p.door.is_empty() || p.door == format!(":{port}/{}", path.split('?').next().unwrap_or_default());
            named || (there && door)
        }
    }
}

/// While somebody is looking.
pub fn watch() -> impl Stream<Item = Printers> {
    /// How many looks at the network go by between two of the slow ones.
    const SLOW: u32 = 6;
    worker("printers", |emit| {
        let mut others: Option<Vec<Found>> = None;
        for turn in 0u32.. {
            let Some(queues) = added() else {
                if !emit(Printers::default()) {
                    return;
                }
                thread::sleep(Duration::from_secs(5));
                continue;
            };
            let near = announced();
            let now = |others: &Option<Vec<Found>>, queues: Vec<Queue>| Printers { there: true, around: sort_out(&near, others.as_deref().unwrap_or_default(), &queues), added: queues, looking: others.is_none() };
            if !emit(now(&others, queues)) {
                return;
            }
            if others.is_none() || turn % SLOW == 0 {
                others = Some(searched());
                if !emit(now(&others, added().unwrap_or_default())) {
                    return;
                }
            }
            thread::sleep(Duration::from_secs(4));
        }
    })
}

impl Printers {
    /// With what is added now, without waiting for the next look.
    pub fn renew(&mut self, queues: Vec<Queue>) {
        self.around.retain(|p| !queues.iter().any(|q| is_that(q, p)));
        self.added = queues;
    }
}

// ── What can be done with them ──

fn order(program: &str, args: &[&str]) -> Result<(), Failed> {
    let Some(r) = run(program, args) else { return Err(Failed::Other) };
    if r.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&r.stderr);
    eprintln!("{program}: {}", why.trim());
    Err(reason(&why))
}

fn reason(why: &str) -> Failed {
    let has = |words: &[&str]| words.iter().any(|w| why.contains(w));
    match () {
        () if has(&["Forbidden", "Unauthorized", "not-authorized", "Password"]) => Failed::NotAllowed,
        () if has(&["Unable to connect", "Unable to resolve", "Unable to locate", "Host is down", "timed out", "refused", "unreachable", "No route"]) => Failed::NoAnswer,
        () => Failed::Other,
    }
}

/// A name that CUPS accepts and nobody has.
fn new_id(name: &str, taken: &HashSet<&str>) -> String {
    let words: Vec<&str> = name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let id: String = words.join("_").chars().take(60).collect();
    let id = if id.is_empty() { "printer".to_owned() } else { id };
    if !taken.contains(id.as_str()) {
        return id;
    }
    (2..).map(|n| format!("{id}_{n}")).find(|n| !taken.contains(n.as_str())).unwrap_or(id)
}

/// The best one for that model, from what `lpinfo -m` tells.
fn driver(list: &str, model: &str) -> Option<String> {
    let model = model.to_lowercase();
    // That of the "LaserJet 4 Plus" is not the one of the "LaserJet 4".
    let fits = |name: &str| {
        let rest = name.to_lowercase().strip_prefix(&model)?.to_owned();
        let rest = rest.trim_start_matches(" series").trim_start();
        (rest.is_empty() || rest.starts_with(['-', ',', '(']) || rest.starts_with("foomatic")).then_some(())
    };
    let mut all = list.lines().filter_map(|l| l.split_once(' ')).filter(|(_, name)| fits(name).is_some());
    let first = all.next()?;
    let best = if first.1.contains("recommended") { first } else { all.find(|(_, n)| n.contains("recommended")).unwrap_or(first) };
    Some(best.0.to_owned())
}

/// Leaves it ready to print. It may take half a minute: CUPS asks the printer what it can do.
pub fn add(p: &Found) -> Result<(), Failed> {
    let before = queues().ok_or(Failed::Other)?;
    // Over one that CUPS made up, the new one would go away with it.
    let (passing, before): (Vec<_>, Vec<_>) = before.into_iter().partition(|q| q.passing && q.waiting == 0);
    let id = new_id(&p.name, &before.iter().map(|q| q.id.as_str()).collect());
    if passing.iter().any(|q| q.id == id) {
        order("lpadmin", &["-x", &id])?;
    }
    let with = |driver: &str| {
        let mut args = vec!["-p", &id, "-E", "-v", &p.uri, "-D", &p.name, "-m", driver];
        if !p.about.is_empty() && p.about != p.model {
            args.extend(["-L", &p.about]);
        }
        let r = order("lpadmin", &args);
        if r.is_err() && r != Err(Failed::NotAllowed) {
            // It may leave half of it.
            let _ = run("lpadmin", &["-x", &id]);
        }
        r
    };
    let mut done = if p.ipp { with("everywhere") } else { Err(Failed::NoDriver) };
    if matches!(done, Err(Failed::NoDriver | Failed::Other)) {
        done = match driver(&said("lpinfo", &["--make-and-model", &p.model, "-m"]), &p.model).filter(|_| !p.model.is_empty()) {
            Some(d) => with(&d),
            None => Err(Failed::NoDriver),
        };
    }
    done?;
    if default().is_none() {
        let _ = make_default(&id);
    }
    Ok(())
}

pub fn remove(id: &str) -> Result<(), Failed> {
    order("lpadmin", &["-x", id])
}

pub fn make_default(id: &str) -> Result<(), Failed> {
    order("lpadmin", &["-d", id])?;
    // One chosen before only for this person goes first.
    if default().as_deref() == Some(id) { Ok(()) } else { order("lpoptions", &["-d", id]) }
}

pub fn resume(id: &str) -> Result<(), Failed> {
    order("cupsaccept", &[id])?;
    order("cupsenable", &[id])
}

/// Everything that waits in it.
pub fn cancel(id: &str) -> Result<(), Failed> {
    order("cancel", &["-a", id])
}

/// The dragon and what computer this is.
pub fn test_page(id: &str) -> Result<(), Failed> {
    let name = ask(id).and_then(|a| from_json(&a, None)).map_or_else(|| id.to_owned(), |q| q.name);
    let written = || {
        let paths = Paths::from_env()?;
        let file = paths.state.join("testpage.pdf");
        paths::write_file(&file, &testpage::page(&paths, &apply::load(&paths)?.1, &name)?)?;
        Ok(file)
    };
    let file = written().map_err(|e: Failure| {
        eprintln!("{e}");
        Failed::Other
    })?;
    order("lp", &["-d", id, "-t", t("Test page"), "-o", "fit-to-page", "--", &file.to_string_lossy()])
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{Failed, Found, Queue, State, Trouble, decode, driver, encode, from_avahi, from_cups, from_json, new_id, reason, sort_out};

    const AVAHI: &str = r#"+;v0;IPv4;HP\032OfficeJet\032\040Ana\039s\041;_ipp._tcp;local
=;v0;IPv4;HP\032OfficeJet\032\040Ana\039s\041;_ipp._tcp;local;prn.local;192.168.7.2;8631;"rp=ipp/print" "ty=HP OfficeJet Pro 9010" "note=Study; left" "pdl=image/urf"
=;v0;IPv6;HP\032OfficeJet\032\040Ana\039s\041;_ipp._tcp;local;prn.local;fe80::2;8631;"rp=ipp/print" "ty=HP OfficeJet Pro 9010"
=;lo;IPv4;Canon\032G3010\032\195\177;_ipp._tcp;local;mac.local;127.0.0.1;60000;"rp=ipp/print" "ty=Canon G3010 series" "note=""#;

    const CUPS: &str = "Device: uri = socket
        class = network
        info = AppSocket/HP JetDirect
        make-and-model = Unknown
        device-id = 
        location = 
Device: uri = dnssd://HP%20OfficeJet%20(Ana's)._printer._tcp.local/
        class = network
        info = HP OfficeJet (Ana's)
        make-and-model = Unknown
        device-id = 
        location = 
Device: uri = socket://192.168.7.2
        class = network
        info = HP OfficeJet Pro 9010
        make-and-model = HP OfficeJet Pro 9010
        device-id = MFG:HP;MDL:OfficeJet Pro 9010;
        location = 
Device: uri = socket://192.168.7.9:9100
        class = network
        info = HP LaserJet 4
        make-and-model = HP LaserJet 4
        device-id = MFG:HP;MDL:LaserJet 4;
        location = Attic
Device: uri = usb://Canon/G3010%20series?serial=1
        class = direct
        info = Canon G3010 series
        make-and-model = Canon G3010 series
        device-id = MFG:Canon;MDL:G3010 series;
        location = 
Device: uri = ipps://HP%20OfficeJet%20(Ana's)._ipps._tcp.local/
        class = network
        info = HP OfficeJet Pro 9010 (driverless)
        make-and-model = HP OfficeJet Pro 9010
        device-id = MFG:HP;MDL:OfficeJet Pro 9010;
        location = 
Device: uri = serial:/dev/ttyS0?baud=115200
        class = serial
        info = Serial Port #1
        make-and-model = Unknown
        device-id = 
        location = 
";

    fn announced() -> Vec<Found> {
        let mut all = Vec::new();
        from_avahi(AVAHI, "_ipp._tcp", &mut all);
        from_avahi(AVAHI, "_ipps._tcp", &mut all);
        all.into_iter().map(|(p, _)| p).collect()
    }

    #[test]
    fn the_ones_that_say_they_are_there() {
        let all = announced();
        assert_eq!(all.len(), 2, "each one once, however many ways it is heard");
        assert_eq!((all[0].name.as_str(), all[0].about.as_str(), all[0].cable), ("HP OfficeJet (Ana's)", "Study; left", false));
        assert_eq!(all[0].uri, "dnssd://HP%20OfficeJet%20%28Ana%27s%29._ipp._tcp.local/");
        assert_eq!((all[1].name.as_str(), all[1].about.as_str(), all[1].cable), ("Canon G3010 ñ", "Canon G3010 series", true));
        assert_eq!(decode(&encode("a.b ñ%'")), "a.b ñ%'");
    }

    #[test]
    fn each_printer_once() {
        let names = |added: &[Queue]| sort_out(&announced(), &from_cups(CUPS), added).into_iter().map(|p| p.name).collect::<Vec<_>>();
        assert_eq!(names(&[]), ["Canon G3010 ñ", "HP LaserJet 4", "HP OfficeJet (Ana's)"]);
        let at = |uri: &str| Queue { uri: uri.into(), ..Queue::default() };
        for uri in ["dnssd://HP%20OfficeJet%20(Ana's)._ipps._tcp.local/?uuid=1", "ipp://PRN.local:8631/ipp/print", "ipp://HP%20OfficeJet%20%28Ana%27s%29._ipp._tcp.local/", "socket://192.168.7.2", "ipps://[fe80::2]:8631/ipp/print?x"] {
            assert_eq!(names(&[at(uri)]), ["Canon G3010 ñ", "HP LaserJet 4"], "{uri}");
        }
        assert_eq!(names(&[at("socket://192.168.7.9:9100")]).len(), 2);
        assert_eq!(names(&[at("ipp://127.0.0.1:60000/ipp/print")]).len(), 2);
        assert_eq!(names(&[at("ipp://prn.local:631/printers/other")]).len(), 3, "another one of the same computer");
    }

    #[test]
    fn queues() {
        let of = |text: &str| from_json(format!(r#"[{{"group-tag":"operation-attributes-tag"}},{{{text}}}]"#).as_bytes(), Some("HP-1"));
        let q = of(r#""printer-name":"HP-1","printer-info":"HP Pro (Ana's)","printer-state":5,"printer-state-reasons":["paused","media-empty-error"],"printer-is-accepting-jobs":true,"printer-is-temporary":false,"queued-job-count":2"#).unwrap();
        assert_eq!((q.name.as_str(), q.waiting, q.is_default, q.state, q.trouble, q.passing), ("HP Pro (Ana's)", 2, true, State::Paused, Some(Trouble::Paper), false));
        let q = of(r#""printer-name":"x","printer-state":4,"printer-state-reasons":"none","printer-is-accepting-jobs":true,"printer-is-temporary":true"#).unwrap();
        assert_eq!((q.name.as_str(), q.state, q.trouble, q.passing), ("x", State::Printing, None, true));
        assert_eq!(of(""), None);
        assert_eq!(from_json(b"nothing", None), None);
    }

    #[test]
    fn drivers() {
        let list = "a.ppd HP LaserJet 4 Plus - CUPS+Gutenprint\nb.ppd HP LaserJet 4 - CUPS+Gutenprint\nc.ppd HP LaserJet 4 Foomatic/ljet4 (recommended)\n";
        assert_eq!(driver(list, "HP LaserJet 4").as_deref(), Some("c.ppd"));
        assert_eq!(driver(list, "HP LaserJet 4 Plus").as_deref(), Some("a.ppd"));
        assert_eq!(driver(list, "HP LaserJet"), None);
    }

    #[test]
    fn names_and_reasons() {
        assert_eq!(new_id("HP Pro (Ana's)", &HashSet::from(["HP_Pro_Ana_s"])), "HP_Pro_Ana_s_2");
        assert_eq!(new_id("プリンタ", &HashSet::new()), "printer");
        assert_eq!(reason("lpadmin: Forbidden"), Failed::NotAllowed);
        assert_eq!(reason("lpadmin: Unable to connect to prn.local:9100: Host is down"), Failed::NoAnswer);
    }
}

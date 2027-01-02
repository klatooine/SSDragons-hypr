//! Docker itself, through its socket. What runs as root is this.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::Arc,
    thread::{self, JoinHandle},
    time::Duration,
};

use serde_json::{Value, json};

use crate::ask::{Ask, Kind, Said, Waste, Wrong, is_name};

pub const SOCKET: &str = "/run/docker.sock";

/// The version of its language this was written for. When Docker forgets it, the oldest it knows.
const VERSION: (u16, u16) = (1, 44);
/// Stopping a container may take as long as it was told to wait, and cleaning even more.
const PATIENCE: Duration = Duration::from_secs(600);
/// More than this is not an answer, but something that went wrong.
const MOST: u64 = 64 << 20;
const LINES: u16 = 500;
/// Of what a container wrote, only the end: there may be lines without end.
const MOST_WRITTEN: usize = 256 << 10;

/// `{"dangling":["false"]}`: also those that have a name.
const WITH_NAME: &str = "%7B%22dangling%22%3A%5B%22false%22%5D%7D";
/// `{"type":["container","image","volume","network"]}`
const WHAT_COUNTS: &str = "%7B%22type%22%3A%5B%22container%22%2C%22image%22%2C%22volume%22%2C%22network%22%5D%7D";

type Answer = Result<Value, Wrong>;

pub struct Daemon {
    socket: PathBuf,
}

struct Reply {
    code: u16,
    /// The headers, in lowercase.
    head: String,
    body: BufReader<UnixStream>,
}

fn away(e: &io::Error) -> Wrong {
    Wrong { code: None, text: e.to_string() }
}

fn bad_name() -> Wrong {
    Wrong { code: Some(400), text: "That is not a name.".into() }
}

impl Daemon {
    pub fn new(socket: impl Into<PathBuf>) -> Self {
        Self { socket: socket.into() }
    }

    /// With HTTP/1.0 the answer comes as it is, and ends when the line is cut.
    fn send(&self, method: &str, address: &str, patience: Option<Duration>) -> Result<Reply, Wrong> {
        let open = || {
            let mut s = UnixStream::connect(&self.socket)?;
            s.set_read_timeout(patience)?;
            s.set_write_timeout(Some(Duration::from_secs(10)))?;
            write!(s, "{method} {address} HTTP/1.0\r\nHost: docker\r\nContent-Length: 0\r\n\r\n")?;
            let mut body = BufReader::new(s);
            let (mut head, mut line) = (String::new(), String::new());
            while (&mut body).take(64 << 10).read_line(&mut line)? > 2 {
                head.push_str(&line.to_ascii_lowercase());
                line.clear();
            }
            let code = head.split(' ').nth(1).and_then(|c| c.parse().ok()).ok_or(io::ErrorKind::InvalidData)?;
            Ok(Reply { code, head, body })
        };
        open().map_err(|e| away(&e))
    }

    fn ask(&self, method: &str, address: &str) -> Result<(String, Vec<u8>), Wrong> {
        let r = self.send(method, address, Some(PATIENCE))?;
        let mut body = Vec::new();
        r.body.take(MOST).read_to_end(&mut body).map_err(|e| away(&e))?;
        // 304: it was already started, or stopped.
        if matches!(r.code, 200..=299 | 304) {
            return Ok((r.head, body));
        }
        let text = serde_json::from_slice::<Value>(&body).ok().and_then(|v| Some(v["message"].as_str()?.to_owned()));
        Err(Wrong { code: Some(r.code), text: text.unwrap_or_else(|| String::from_utf8_lossy(&body).trim().to_owned()) })
    }

    fn version(&self) -> Result<String, Wrong> {
        let v = serde_json::from_slice::<Value>(&self.ask("GET", "/version")?.1).unwrap_or_default();
        let oldest = v["MinAPIVersion"].as_str().and_then(|v| v.split_once('.')).and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
        let (a, b) = oldest.unwrap_or(VERSION).max(VERSION);
        Ok(format!("/v{a}.{b}"))
    }

    fn get(&self, address: &str) -> Answer {
        let (_, body) = self.ask("GET", address)?;
        serde_json::from_slice(&body).map_err(|e| Wrong { code: Some(500), text: e.to_string() })
    }

    fn order(&self, method: &str, address: &str) -> Answer {
        self.ask(method, address).map(|_| Value::Null)
    }

    pub fn answer(&self, ask: &Ask) -> Answer {
        let v = self.version()?;
        let container = |id: &String| if is_name(id, Kind::Container) { Ok(format!("{v}/containers/{id}")) } else { Err(bad_name()) };
        match ask {
            Ask::Look => Ok(json!({
                "containers": self.get(&format!("{v}/containers/json?all=1"))?,
                "images": self.get(&format!("{v}/images/json"))?,
                "volumes": self.get(&format!("{v}/volumes"))?["Volumes"],
                "networks": self.get(&format!("{v}/networks"))?,
            })),
            Ask::Space => self.get(&format!("{v}/system/df")),
            Ask::Load(ids) => {
                let all: Vec<String> = ids.iter().map(container).collect::<Result<_, _>>()?;
                let now = thread::scope(|s| {
                    let asked: Vec<_> = all.iter().map(|c| s.spawn(move || self.get(&format!("{c}/stats?stream=false&one-shot=true")))).collect();
                    // One that stopped meanwhile has nothing to say.
                    asked.into_iter().zip(ids).filter_map(|(a, id)| Some((id.clone(), load(&a.join().ok()?.ok()?)))).collect()
                });
                Ok(Value::Object(now))
            }
            Ask::Inspect(id) => self.get(&format!("{}/json", container(id)?)),
            Ask::Logs(id) => {
                let (head, body) = self.ask("GET", &format!("{}/logs?stdout=1&stderr=1&tail={LINES}", container(id)?))?;
                let text = if head.contains("docker.raw-stream") { body } else { unwrap(&body) };
                Ok(Value::String(written(&text)))
            }
            Ask::Start(id) => self.order("POST", &format!("{}/start", container(id)?)),
            Ask::Stop(id) => self.order("POST", &format!("{}/stop", container(id)?)),
            Ask::Restart(id) => self.order("POST", &format!("{}/restart", container(id)?)),
            Ask::Remove(kind, id) => {
                if !is_name(id, *kind) {
                    return Err(bad_name());
                }
                self.order("DELETE", &match kind {
                    // Even if it is running: the window already said so.
                    Kind::Container => format!("{v}/containers/{id}?force=1"),
                    Kind::Image => format!("{v}/images/{id}"),
                    Kind::Volume => format!("{v}/volumes/{id}"),
                    Kind::Network => format!("{v}/networks/{id}"),
                })
            }
            Ask::Clean(Waste::Containers) => self.order("POST", &format!("{v}/containers/prune")),
            Ask::Clean(Waste::Images) => self.order("POST", &format!("{v}/images/prune?filters={WITH_NAME}")),
            Ask::Clean(Waste::Build) => self.order("POST", &format!("{v}/build/prune?all=1")),
            Ask::Watch => Ok(Value::Null),
        }
    }

    /// Calls `changed` with each thing that happens, until Docker stops or it returns `false`.
    pub fn watch(&self, mut changed: impl FnMut() -> bool) -> Result<(), Wrong> {
        let r = self.send("GET", &format!("{}/events?filters={WHAT_COUNTS}", self.version()?), None)?;
        for line in r.body.lines() {
            let Ok(line) = line else { break };
            let what = serde_json::from_str::<Value>(&line).unwrap_or_default();
            if matters(what["Action"].as_str().unwrap_or_default()) && !changed() {
                break;
            }
        }
        Ok(())
    }
}

/// Containers that look after their own health run something inside every few seconds.
fn matters(action: &str) -> bool {
    !action.is_empty() && !["exec_", "attach", "detach", "top", "resize", "archive-path", "extract-to-dir", "copy", "export"].iter().any(|a| action.starts_with(a))
}

/// Of all the figures Docker gives, those that are drawn.
fn load(v: &Value) -> Value {
    let number = |v: &Value| v.as_u64().unwrap_or(0);
    let inside = &v["memory_stats"]["stats"];
    // What is kept of the files can be let go at any time: "docker stats" does not count it either.
    let files = inside["inactive_file"].as_u64().or(inside["total_inactive_file"].as_u64()).unwrap_or(0);
    let network = |way: &str| -> u64 { v["networks"].as_object().into_iter().flat_map(|all| all.values()).map(|n| number(&n[way])).sum() };
    json!({
        "cpu": number(&v["cpu_stats"]["cpu_usage"]["total_usage"]),
        "system": number(&v["cpu_stats"]["system_cpu_usage"]),
        "cpus": number(&v["cpu_stats"]["online_cpus"]),
        "memory": number(&v["memory_stats"]["usage"]).saturating_sub(files),
        "limit": number(&v["memory_stats"]["limit"]),
        "down": network("rx_bytes"),
        "up": network("tx_bytes"),
    })
}

/// Without a terminal, what a container writes comes in pieces: four bytes say whether it is an
/// error, four how long it is, and then the text.
fn unwrap(mut b: &[u8]) -> Vec<u8> {
    let mut all = Vec::with_capacity(b.len());
    while let Some((head, rest)) = b.split_first_chunk::<8>() {
        let size = u32::from_be_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let (piece, rest) = rest.split_at(size.min(rest.len()));
        all.extend_from_slice(piece);
        b = rest;
    }
    all
}

/// Only the text: no colors, no moves of the cursor.
fn written(b: &[u8]) -> String {
    let b = &b[b.len().saturating_sub(MOST_WRITTEN)..];
    let text = String::from_utf8_lossy(b);
    let (mut all, mut chars) = (String::with_capacity(text.len()), text.chars().peekable());
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => match chars.next() {
                Some('[') => while chars.next().is_some_and(|c| !('@'..='~').contains(&c)) {},
                // The title of the window, and the like: up to a bell or an ESC \.
                Some(']') => while chars.next().is_some_and(|c| c != '\x07' && c != '\\') {},
                _ => {}
            },
            '\t' => all.push_str("    "),
            '\n' => all.push('\n'),
            c if c.is_control() => {}
            c => all.push(c),
        }
    }
    all
}

/// Attends to what is asked, each thing on its own, until nobody asks anymore.
pub fn serve(daemon: &Arc<Daemon>, asked: impl BufRead, say: impl Fn(&Said) -> bool + Clone + Send + 'static) {
    say(&Said::Hello);
    let mut orders = Vec::new();
    for line in asked.lines() {
        let Ok(line) = line else { break };
        let Ok(ask) = serde_json::from_str::<Ask>(&line) else { continue };
        let (daemon, say, changes) = (Arc::clone(daemon), say.clone(), ask.changes());
        let work = thread::spawn(move || {
            let answer = daemon.answer(&ask);
            let watch = ask == Ask::Watch && answer.is_ok();
            say(&Said::Answer(ask, answer));
            if watch {
                let _ = daemon.watch(|| say(&Said::Changed));
                say(&Said::Gone);
            }
        });
        orders.retain(|o: &JoinHandle<()>| !o.is_finished());
        if changes {
            orders.push(work);
        }
    }
    // The window was closed: what was ordered is not left halfway.
    for order in orders {
        let _ = order.join();
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::net::UnixListener, sync::Mutex};

    use super::*;

    #[test]
    fn joins_the_pieces_of_what_was_written() {
        let piece = |to: u8, text: &str| [&[to, 0, 0, 0][..], &u32::try_from(text.len()).unwrap().to_be_bytes(), text.as_bytes()].concat();
        let all = [piece(1, "one\n"), piece(2, "\x1b[31mtwo\x1b[0m\r\n"), piece(1, "\x1b]0;title\x07three\t!")].concat();
        assert_eq!(written(&unwrap(&all)), "one\ntwo\nthree    !");
        // Cut halfway.
        assert_eq!(unwrap(&all[..10]), b"on");
    }

    #[test]
    fn the_checks_of_health_are_not_news() {
        assert!(matters("start") && matters("health_status: unhealthy") && matters("destroy"));
        assert!(!matters("exec_start: redis-cli ping") && !matters(""));
    }

    /// A made-up Docker, to see what it is asked for.
    #[test]
    fn asks_docker() {
        let at = std::env::temp_dir().join(format!("drg-docker-{}.sock", std::process::id()));
        let _ = fs::remove_file(&at);
        let listener = UnixListener::bind(&at).unwrap();
        thread::spawn(move || {
            for s in listener.incoming().flatten() {
                let mut line = String::new();
                let mut r = BufReader::new(s);
                r.read_line(&mut line).unwrap();
                let (code, body) = match line.split(' ').nth(1).unwrap() {
                    "/version" => (200, r#"{"ApiVersion":"1.70","MinAPIVersion":"1.50"}"#),
                    "/v1.50/containers/abc/start" => (304, ""),
                    "/v1.50/volumes/data" => (409, r#"{"message":"volume is in use"}"#),
                    other => panic!("{other}"),
                };
                write!(r.get_mut(), "HTTP/1.0 {code} X\r\nA: b\r\n\r\n{body}").unwrap();
            }
        });
        let said = Arc::new(Mutex::new(Vec::new()));
        let asked = [Ask::Start("abc".into()), Ask::Remove(Kind::Volume, "data".into()), Ask::Stop("../x".into())].map(|a| serde_json::to_string(&a).unwrap()).join("\n");
        let to = Arc::clone(&said);
        serve(&Arc::new(Daemon::new(&at)), asked.as_bytes(), move |s| {
            to.lock().unwrap().push(s.clone());
            true
        });
        fs::remove_file(&at).unwrap();
        let said = said.lock().unwrap();
        let answer = |ask: &Ask| said.iter().find_map(|s| if let Said::Answer(a, r) = s { (a == ask).then(|| r.clone()) } else { None }).unwrap();
        assert_eq!(said[0], Said::Hello);
        assert!(answer(&Ask::Start("abc".into())).is_ok());
        assert_eq!(answer(&Ask::Remove(Kind::Volume, "data".into())), Err(Wrong { code: Some(409), text: "volume is in use".into() }));
        assert_eq!(answer(&Ask::Stop("../x".into())).unwrap_err().code, Some(400));
        drop(said);
        assert_eq!(Daemon::new("/nowhere").answer(&Ask::Look).unwrap_err().code, None);
    }
}

//! The side of the window: starts the one that runs as root and keeps the pipe.

use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::Path,
    process::{ChildStdin, Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
};

use iced::futures::Stream;
use shell::feeds::worker;

use crate::{
    ask::{Ask, Said},
    daemon::SOCKET,
};

const HELPER: &str = "/usr/local/lib/drg/docker";
const DOCKER: &str = "/usr/bin/dockerd";

/// To ask for things. It ends with the window, and with it the one that runs as root.
#[derive(Debug, Clone)]
pub struct Link(Arc<Mutex<ChildStdin>>);

impl Link {
    /// The answer comes in its own time, as `News::Said`.
    pub fn ask(&self, ask: &Ask) {
        let Ok(line) = serde_json::to_string(ask) else { return };
        let mut to = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // If it is no longer there, `News::Closed` is on its way.
        let _ = writeln!(to, "{line}");
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    /// Docker is not installed.
    Missing,
    /// The password was not given.
    NotAllowed,
    Broken,
}

#[derive(Debug, Clone)]
pub enum News {
    Open(Link),
    Said(Said),
    Closed(Closed),
}

/// `attempt` only tells one time from another: with a new number, it starts again.
pub fn open(_attempt: &u32) -> impl Stream<Item = News> + use<> {
    worker("docker", |emit| {
        let why = talk(emit);
        emit(News::Closed(why));
    })
}

fn talk(emit: &mut dyn FnMut(News) -> bool) -> Closed {
    if !Path::new(DOCKER).exists() {
        return Closed::Missing;
    }
    // Whoever chose to be able to use Docker without sudo is not asked for anything.
    let mut command = if UnixStream::connect(SOCKET).is_ok() { Command::new(HELPER) } else { Command::new("pkexec") };
    if command.get_program() == "pkexec" {
        command.arg(HELPER);
    }
    let mut child = match command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn() {
        Ok(child) => child,
        Err(e) => {
            eprintln!("{HELPER}: {e}");
            return Closed::Broken;
        }
    };
    let (Some(to), Some(from)) = (child.stdin.take(), child.stdout.take()) else { return Closed::Broken };
    let mut link = Some(Link(Arc::new(Mutex::new(to))));
    for line in BufReader::new(from).lines() {
        let Ok(line) = line else { break };
        let Ok(said) = serde_json::from_str::<Said>(&line) else { continue };
        let news = match (&said, link.take()) {
            (Said::Hello, Some(link)) => News::Open(link),
            _ => News::Said(said),
        };
        if !emit(news) {
            break;
        }
    }
    drop(link);
    // pkexec says these two when the question was closed or the password was wrong.
    match child.wait().ok().and_then(|s| s.code()) {
        Some(126 | 127) => Closed::NotAllowed,
        _ => Closed::Broken,
    }
}

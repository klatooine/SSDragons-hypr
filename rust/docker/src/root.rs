//! Asks Docker, as root, what `drg-docker` tells it through its input. pkexec starts it, with
//! the password (system/com.ssdragons.drg.policy).

use std::{
    io::{self, Write},
    sync::Arc,
};

use docker::{
    ask::Said,
    daemon::{Daemon, SOCKET, serve},
};

fn main() {
    let say = |said: &Said| {
        let Ok(line) = serde_json::to_string(said) else { return false };
        // All in one go, so that two answers never mix.
        let mut out = io::stdout().lock();
        writeln!(out, "{line}").and_then(|()| out.flush()).is_ok()
    };
    serve(&Arc::new(Daemon::new(SOCKET)), io::stdin().lock(), say);
}

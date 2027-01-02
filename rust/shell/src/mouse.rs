//! The battery of a wireless mouse, and what was chosen for it put back each time it wakes up.
//!
//! Linux says when something changes, so nothing is asked in between: with the mouse still, or
//! with none, this thread sleeps.

use std::{thread, time::Duration};

use drg_core::{
    game,
    mouse::{self, Charge, Problem},
    paths::Paths,
    settings::Prefs,
};
use iced::futures::Stream;
use rustix::{
    fd::OwnedFd,
    io::Errno,
    net::{
        AddressFamily, RecvFlags, SocketFlags, SocketType, bind,
        netlink::{KOBJECT_UEVENT, SocketAddrNetlink},
        recv, socket_with,
    },
};

use crate::feeds::worker;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum News {
    /// Only its battery may have changed.
    Battery,
    /// It has just arrived or woken up, and it may have forgotten what was chosen.
    Mouse,
}

/// What Linux says of each thing that is plugged, unplugged or changes: a line and then
/// `NAME=value`, with zeros between them.
fn news(message: &[u8]) -> Option<News> {
    let has = |what: &[u8]| message.split(|b| *b == 0).any(|l| l == what);
    if has(b"SUBSYSTEM=hidraw") {
        return has(b"ACTION=add").then_some(News::Mouse);
    }
    if !has(b"SUBSYSTEM=power_supply") {
        return None;
    }
    // That of the computer does not say it. When one goes away, it says nothing more.
    Some(if has(b"POWER_SUPPLY_SCOPE=Device") && !has(b"POWER_SUPPLY_ONLINE=0") { News::Mouse } else { News::Battery })
}

fn listen() -> rustix::io::Result<OwnedFd> {
    let s = socket_with(AddressFamily::NETLINK, SocketType::DGRAM, SocketFlags::CLOEXEC, Some(KOBJECT_UEVENT))?;
    // Group 1 is Linux itself; the other one is udev, which comes later.
    bind(&s, &SocketAddrNetlink::new(0, 1))?;
    Ok(s)
}

/// Sleeps until there is some.
fn wait(socket: &OwnedFd) -> News {
    let mut m = [0u8; 8192];
    loop {
        match recv(socket, &mut m, RecvFlags::empty()) {
            Ok((n, _)) => {
                if let Some(news) = news(&m[..n]) {
                    return news;
                }
            }
            Err(Errno::INTR) => {}
            // So many at once that some were lost: it may have been one of those.
            Err(Errno::NOBUFS) => return News::Mouse,
            Err(_) => thread::sleep(Duration::from_secs(5)),
        }
    }
}

fn put_chosen() {
    let Ok(paths) = Paths::from_env() else { return };
    let Ok(prefs) = Prefs::load(&paths) else { return };
    // Just plugged in, udev has not given the permission yet.
    for pause in [20, 60, 200, 600, 0] {
        match mouse::put_chosen(&paths, &prefs, game::is_on(&paths)) {
            Err(Problem::NotAllowed | Problem::Away) if pause > 0 => thread::sleep(Duration::from_millis(pause)),
            Err(e) => return eprintln!("{e}"),
            Ok(()) => return,
        }
    }
}

pub fn watch() -> impl Stream<Item = Option<Charge>> {
    worker("mouse", |emit| {
        // Before looking, so that nothing is missed in between.
        let socket = listen().inspect_err(|e| eprintln!("The mouse: {e}")).ok();
        let (mut before, mut what) = (None, News::Mouse);
        loop {
            let now = mouse::battery();
            if now != before {
                before = now;
                if !emit(now) {
                    return;
                }
            }
            if what == News::Mouse {
                put_chosen();
            }
            what = match &socket {
                Some(s) => wait(s),
                None => {
                    thread::sleep(Duration::from_secs(30));
                    News::Battery
                }
            };
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{News, news};

    #[test]
    fn what_linux_says() {
        let of = |lines: &[&str]| news(lines.join("\0").as_bytes());
        let battery = "change@/devices/x/power_supply/hidpp_battery_0";
        assert_eq!(of(&[battery, "ACTION=change", "SUBSYSTEM=power_supply", "POWER_SUPPLY_ONLINE=1", "POWER_SUPPLY_SCOPE=Device"]), Some(News::Mouse));
        assert_eq!(of(&[battery, "ACTION=change", "SUBSYSTEM=power_supply", "POWER_SUPPLY_ONLINE=0", "POWER_SUPPLY_SCOPE=Device"]), Some(News::Battery));
        assert_eq!(of(&["remove@/x", "ACTION=remove", "SUBSYSTEM=power_supply"]), Some(News::Battery));
        assert_eq!(of(&["add@/x/hidraw/hidraw3", "ACTION=add", "SUBSYSTEM=hidraw", "DEVNAME=hidraw3"]), Some(News::Mouse));
        assert_eq!(of(&["remove@/x/hidraw/hidraw3", "ACTION=remove", "SUBSYSTEM=hidraw"]), None);
        assert_eq!(of(&["add@/x", "ACTION=add", "SUBSYSTEM=usb"]), None);
    }
}

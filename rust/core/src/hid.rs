//! What mice and headsets are talked to through: the `hidraw` files of Linux.

use std::{
    fmt, fs,
    fs::{File, OpenOptions},
    io::{ErrorKind, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::OFlags,
};

use crate::{Failure, devices::Id, system::text};

/// How long a device has to answer. Awake, it takes one or two milliseconds.
pub const PATIENCE: Duration = Duration::from_millis(400);

/// The numbers of what is behind a `hidraw`, and its descriptor.
pub fn numbers(d: &Path) -> Option<(Id, Vec<u8>)> {
    let about = text(&d.join("device/uevent"))?;
    // `HID_ID=0003:0000046D:000040A9`
    let mut id = about.lines().find_map(|l| l.strip_prefix("HID_ID="))?.split(':').skip(1).map(|n| u32::from_str_radix(n, 16).ok().and_then(|n| u16::try_from(n).ok()));
    let id = Id { maker: id.next()??, product: id.next()?? };
    Some((id, fs::read(d.join("device/report_descriptor")).ok()?))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Asleep, off or too far.
    Away,
    /// Without the rule of udev, only root can talk to it.
    NotAllowed,
    /// It says no, or something that makes no sense.
    Refused,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Away => "It does not answer. Switch it on or move it, and try again.",
            Self::NotAllowed => "There is no permission to talk to it. \"drg update\" gives it.",
            Self::Refused => "It did not accept it.",
        })
    }
}

impl From<Problem> for Failure {
    fn from(p: Problem) -> Self {
        Self(p.to_string())
    }
}

pub type Answer<T> = Result<T, Problem>;

/// What carries the messages: the device or, in the tests, one made up.
pub trait Wire {
    fn send(&mut self, message: &[u8]) -> Answer<()>;
    /// The next message, whatever it is, and how much there is of it.
    fn next(&mut self, message: &mut [u8; 64], until: Instant) -> Answer<usize>;
}

fn lost(e: &std::io::Error) -> Problem {
    if e.kind() == ErrorKind::PermissionDenied { Problem::NotAllowed } else { Problem::Away }
}

impl Wire for File {
    fn send(&mut self, message: &[u8]) -> Answer<()> {
        self.write_all(message).map_err(|e| lost(&e))
    }

    fn next(&mut self, message: &mut [u8; 64], until: Instant) -> Answer<usize> {
        loop {
            match self.read(message) {
                Ok(n) if n > 0 => return Ok(n),
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                _ => return Err(Problem::Away),
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Problem::Away);
            }
            let left = Timespec::try_from(left).map_err(|_| Problem::Away)?;
            let _ = poll(&mut [PollFd::new(self, PollFlags::IN)], Some(&left));
        }
    }
}

/// One at a time: two at once would get in each other's way.
pub fn open<T>(node: &Path, job: impl FnOnce(&mut dyn Wire) -> Answer<T>) -> Answer<T> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    job(&mut file(node)?)
}

pub fn file(node: &Path) -> Answer<File> {
    OpenOptions::new().read(true).write(true).custom_flags(OFlags::NONBLOCK.bits() as i32).open(node).map_err(|e| lost(&e))
}

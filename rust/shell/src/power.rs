//! The power profile: saving, balanced or performance. Whoever serves it
//! (power-profiles-daemon, or tuned in its place) answers to the same name.

use std::collections::HashMap;

use drg_core::i18n::t;
use zbus::{
    blocking::{Connection, Proxy},
    zvariant::OwnedValue,
};

use crate::{feeds::quick, icons as ico};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Saver,
    Balanced,
    Performance,
}

impl Profile {
    fn of(name: &str) -> Option<Self> {
        Some(match name {
            "power-saver" => Self::Saver,
            "balanced" => Self::Balanced,
            "performance" => Self::Performance,
            _ => return None,
        })
    }

    fn id(self) -> &'static str {
        match self {
            Self::Saver => "power-saver",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Saver => t("Saving"),
            Self::Balanced => t("Balanced"),
            Self::Performance => t("Performance"),
        }
    }

    pub fn drawing(self) -> &'static [u8] {
        match self {
            Self::Saver => ico::LEAF,
            Self::Balanced => ico::SCALES,
            Self::Performance => ico::ROCKET,
        }
    }
}

/// The one in use and those this computer has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Power {
    pub now: Profile,
    pub has_performance: bool,
}

impl Power {
    pub fn all(self) -> impl Iterator<Item = Profile> {
        [Profile::Saver, Profile::Balanced, Profile::Performance].into_iter().filter(move |p| *p != Profile::Performance || self.has_performance)
    }
}

fn proxy(bus: &Connection) -> zbus::Result<Proxy<'static>> {
    quick(bus, "net.hadess.PowerProfiles", "/net/hadess/PowerProfiles", "net.hadess.PowerProfiles")
}

/// `None`: nobody serves it here.
pub fn read(bus: &Connection) -> Option<Power> {
    let p = proxy(bus).ok()?;
    let now = Profile::of(&p.get_property::<String>("ActiveProfile").ok()?)?;
    let all: Vec<HashMap<String, OwnedValue>> = p.get_property("Profiles").unwrap_or_default();
    let has_performance = all.iter().filter_map(|x| x.get("Profile")?.downcast_ref::<&str>().ok()).any(|n| n == "performance");
    Some(Power { now, has_performance })
}

pub fn choose(profile: Profile) -> zbus::Result<()> {
    proxy(&Connection::system()?)?.set_property("ActiveProfile", profile.id()).map_err(Into::into)
}

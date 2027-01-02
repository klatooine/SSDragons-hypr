//! What every part of the desktop shares: themes, wallpapers, settings, machine
//! statistics and the calculator. Nothing is drawn here.

/// As people see it. The command, the folders and the programs are still called drg.
pub const NAME: &str = "SSDragons-hypr";

pub mod agenda;
pub mod apply;
pub mod battery;
pub mod boot;
pub mod bootimage;
pub mod capture;
pub mod calc;
pub mod camera;
pub mod details;
pub mod devices;
pub mod equalizer;
pub mod gallery;
pub mod game;
pub mod generate;
pub mod gtk;
pub mod headset;
pub mod hello;
pub mod hid;
pub mod i18n;
pub mod lights;
pub mod mail;
pub mod mouse;
pub mod night;
pub mod palette;
pub mod paths;
pub mod settings;
pub mod shortcuts;
pub mod sun;
pub mod system;
pub mod testpage;
pub mod theme;
pub mod wallpapers;
pub mod weather;
pub mod webapps;

use std::fmt;

/// An error meant to be shown to a person.
#[derive(Debug)]
pub struct Failure(pub String);

pub type Res<T> = Result<T, Failure>;

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Failure {}

impl From<String> for Failure {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl From<&str> for Failure {
    fn from(s: &str) -> Self {
        Self(s.into())
    }
}

/// Adds to a read or write error the file where it happened.
pub fn at<T>(path: &std::path::Path, r: std::io::Result<T>) -> Res<T> {
    r.map_err(|e| Failure(format!("{}: {e}", path.display())))
}

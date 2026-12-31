use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

use crate::{Res, at};

/// Where everything lives.
#[derive(Debug, Clone)]
pub struct Paths {
    /// The folder of the repo.
    pub repo: PathBuf,
    /// Themes and wallpapers for this computer only, outside the repo.
    pub private: PathBuf,
    /// Everyone's own pictures, a folder for each theme. They are the ones on offer.
    pub wallpapers: PathBuf,
    /// What the person chooses: theme, wallpapers, transparency.
    pub settings: PathBuf,
    /// Where programs look for the themes and icons of this person.
    pub data: PathBuf,
    /// Where programs look for their settings.
    pub config: PathBuf,
    /// Generated files. They can be deleted without losing anything.
    pub state: PathBuf,
}

impl Paths {
    pub fn from_env() -> Res<Self> {
        let home = env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or("Cannot find your home folder: HOME is not set.")?;
        let xdg = |var: &str, rest: &str| {
            env::var_os(var)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(rest))
        };
        let (data, config) = (xdg("XDG_DATA_HOME", ".local/share"), xdg("XDG_CONFIG_HOME", ".config"));
        // ~/.config/hypr is a link to the hypr folder of the repo: that tells where it is.
        let linked = || Some(fs::canonicalize(home.join(".config/hypr")).ok()?.parent()?.to_owned()).filter(|r| r.join("themes").is_dir());
        let repo = env::var_os("DRG_REPO").map(PathBuf::from).or_else(linked).unwrap_or_else(|| home.join("drg"));
        Ok(Self {
            repo,
            wallpapers: home.join("Documents/wallpapers"),
            private: data.join("drg/themes"),
            settings: config.join("drg/settings.toml"),
            data,
            config,
            state: xdg("XDG_STATE_HOME", ".local/state").join("drg"),
        })
    }

    pub fn themes(&self) -> PathBuf {
        self.repo.join("themes")
    }
}

/// All or nothing: if the power goes halfway through, the previous file stays.
pub fn write_file(path: &Path, text: &str) -> Res<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    at(dir, fs::create_dir_all(dir))?;
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(".{}.new", std::process::id()));
    let temporary = PathBuf::from(temporary);
    let done = (|| {
        let mut f = fs::File::create(&temporary)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        fs::rename(&temporary, path)
    })();
    if done.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    at(path, done)
}

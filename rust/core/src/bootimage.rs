//! The picture of the boot screen, put there by system/boot-image.sh. Plymouth draws it with
//! system/plymouth/drg.script, which goes back to the logo if it cannot read it.

use std::{
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, Rgba, RgbaImage, imageops};

use crate::{
    Failure, Res, at,
    paths::Paths,
    wallpapers::{self, Wallpaper},
};

const HELPER: &str = "/usr/local/lib/drg/boot-image.sh";
const INSTALLED: &str = "/usr/share/plymouth/themes/drg";
/// It goes into the startup files, which have to stay small.
const PICTURE: (u32, u32) = (1920, 1200);
/// The size of the logo of drg, which is the room that drg.script leaves for it.
const LOGO: (u32, u32) = (560, 350);
const PREVIEW: (u32, u32) = (480, 300);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Fills the screen.
    Picture,
    /// Takes the place of the logo: a picture with nothing around its drawing.
    Logo,
}

impl Kind {
    fn id(self) -> &'static str {
        match self {
            Self::Picture => "picture",
            Self::Logo => "logo",
        }
    }
}

/// A picture as the boot screen wants it.
#[derive(Debug, Clone)]
pub struct Ready {
    pub kind: Kind,
    png: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failed {
    /// The password was not given.
    NotAllowed,
    /// The boot screen of drg is not the one in use.
    NotInUse,
    NoRoom,
    /// It went wrong, and the one before is there again.
    Other,
}

pub fn is_installed() -> bool {
    Path::new(HELPER).exists() && Path::new(INSTALLED).join("drg.script").exists()
}

/// The one in use, if it is not the logo of drg.
pub fn current() -> Option<(Kind, PathBuf)> {
    // In the order of drg.script.
    [Kind::Logo, Kind::Picture].into_iter().map(|k| (k, Path::new(INSTALLED).join(format!("own-{}.png", k.id())))).find(|(_, p)| p.exists())
}

/// Where everyone puts their own, beside the wallpapers.
pub fn folder(paths: &Paths) -> PathBuf {
    paths.wallpapers.join("startup")
}

pub fn own(paths: &Paths) -> Vec<Wallpaper> {
    wallpapers::list([folder(paths)])
}

fn open(path: &Path) -> Res<DynamicImage> {
    let read = || -> image::ImageResult<DynamicImage> {
        let mut reader = ImageReader::open(path)?.with_guessed_format()?;
        let mut limits = Limits::default();
        (limits.max_image_width, limits.max_image_height) = (Some(16384), Some(16384));
        reader.limits(limits);
        let mut decoder = reader.into_decoder()?;
        // The photos of a phone say which way is up.
        let turned = decoder.orientation()?;
        let mut picture = DynamicImage::from_decoder(decoder)?;
        picture.apply_orientation(turned);
        Ok(picture)
    };
    read().map_err(|e| Failure(format!("{}: {e}", path.display())))
}

fn kind_of(picture: &DynamicImage) -> Kind {
    if !picture.color().has_alpha() {
        return Kind::Picture;
    }
    let (w, h) = (picture.width(), picture.height());
    let p = picture.to_rgba8();
    let corners = [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)];
    if corners.iter().all(|(x, y)| p.get_pixel(*x, *y)[3] < 128) { Kind::Logo } else { Kind::Picture }
}

fn smaller(picture: DynamicImage, (w, h): (u32, u32)) -> DynamicImage {
    if picture.width() > w || picture.height() > h { picture.resize(w, h, imageops::FilterType::Lanczos3) } else { picture }
}

/// Makes it the size that the boot screen needs, always as a new PNG.
pub fn prepare(path: &Path) -> Res<Ready> {
    let picture = open(path)?;
    let kind = kind_of(&picture);
    let picture: DynamicImage = match kind {
        Kind::Logo => smaller(picture, LOGO).into_rgba8().into(),
        Kind::Picture => {
            let picture = smaller(picture, PICTURE).into_rgba8();
            let mut flat = RgbaImage::from_pixel(picture.width(), picture.height(), Rgba([0, 0, 0, 255]));
            imageops::overlay(&mut flat, &picture, 0, 0);
            DynamicImage::from(flat).into_rgb8().into()
        }
    };
    let mut png = Vec::new();
    picture.write_to(&mut Cursor::new(&mut png), ImageFormat::Png).map_err(|e| Failure(format!("{}: {e}", path.display())))?;
    Ok(Ready { kind, png })
}

/// How the boot screen will be, small. `None`: the logo of drg.
pub fn preview(paths: &Paths, what: Option<&Ready>) -> Res<RgbaImage> {
    let parts = paths.repo.join("system/plymouth");
    let ours;
    let (kind, picture) = match what {
        Some(r) => (r.kind, image::load_from_memory_with_format(&r.png, ImageFormat::Png).map_err(|e| Failure(e.to_string()))?),
        None => {
            ours = parts.join("logo.png");
            (Kind::Logo, open(&ours)?)
        }
    };
    let (w, h) = PREVIEW;
    // The same colors and places as in drg.script.
    let mut all = RgbaImage::from_fn(w, h, |_, y| {
        let mix = |a: f32, b: f32| ((a + (b - a) * y as f32 / h as f32) * 255.0) as u8;
        Rgba([mix(0.02, 0.01), mix(0.07, 0.03), mix(0.07, 0.03), 255])
    });
    match kind {
        Kind::Picture => {
            imageops::overlay(&mut all, &picture.resize_to_fill(w, h, imageops::FilterType::Triangle).into_rgba8(), 0, 0);
            imageops::overlay(&mut all, &open(&parts.join("shade.png"))?.resize_exact(w, h, imageops::FilterType::Triangle).into_rgba8(), 0, 0);
        }
        Kind::Logo => {
            // As on a screen 1440 wide.
            let size = |n: u32| (n * w / 1440).max(1);
            let logo = picture.resize_exact(size(picture.width()), size(picture.height()), imageops::FilterType::Triangle).into_rgba8();
            let (x, y) = (i64::from(w / 2) - i64::from(logo.width() / 2), i64::from(h * 42 / 100) - i64::from(logo.height() / 2));
            imageops::overlay(&mut all, &logo, x, y);
        }
    }
    for (x, color) in (0..w * 2 / 9).map(|x| (x, if x < w / 9 { [0xf2, 0xc4, 0x6d, 255] } else { [0x1c, 0x45, 0x41, 255] })) {
        for y in 0..2 {
            all.put_pixel(w * 7 / 18 + x, h * 76 / 100 + y, Rgba(color));
        }
    }
    Ok(all)
}

/// The same, of the one in use.
pub fn preview_current(paths: &Paths) -> Res<RgbaImage> {
    let now = current().map(|(kind, path)| at(&path, fs::read(&path)).map(|png| Ready { kind, png })).transpose()?;
    // One that cannot be read is not seen either.
    preview(paths, now.as_ref()).or_else(|_| preview(paths, None))
}

/// Puts it, or the logo of drg. It asks for the password and takes about a minute.
pub fn set(what: Option<&Ready>) -> Result<(), Failed> {
    if !is_installed() {
        return Err(Failed::NotInUse);
    }
    let other = |e: std::io::Error| {
        eprintln!("pkexec: {e}");
        Failed::Other
    };
    let mut child = Command::new("pkexec").args([HELPER, "set", what.map_or("default", |r| r.kind.id())]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().map_err(other)?;
    if let (Some(mut to), Some(r)) = (child.stdin.take(), what) {
        // Without the password nobody reads it: how it ends says why.
        let _ = to.write_all(&r.png);
    }
    match child.wait().map_err(other)?.code() {
        Some(0) => Ok(()),
        Some(3) => Err(Failed::NotInUse),
        Some(4) => Err(Failed::NoRoom),
        Some(126 | 127) => Err(Failed::NotAllowed),
        _ => Err(Failed::Other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(dir: &Path, name: &str, size: (u32, u32), color: [u8; 4]) -> PathBuf {
        let path = dir.join(name);
        let mut p = DynamicImage::from(RgbaImage::from_pixel(size.0, size.1, Rgba(color)));
        if name.ends_with("jpg") {
            p = p.into_rgb8().into();
        }
        p.save(&path).unwrap();
        path
    }

    fn size(r: &Ready) -> (u32, u32) {
        let p = image::load_from_memory(&r.png).unwrap();
        (p.width(), p.height())
    }

    #[test]
    fn a_picture_fills_and_a_drawing_is_a_logo() {
        let dir = tempfile::tempdir().unwrap();
        let photo = prepare(&made(dir.path(), "a.jpg", (4000, 2000), [200, 90, 10, 255])).unwrap();
        assert_eq!((photo.kind, size(&photo)), (Kind::Picture, (1920, 960)));
        // Opaque, although it could be otherwise.
        let opaque = prepare(&made(dir.path(), "b.png", (100, 80), [1, 2, 3, 255])).unwrap();
        assert_eq!((opaque.kind, size(&opaque)), (Kind::Picture, (100, 80)));
        let logo = prepare(&made(dir.path(), "c.png", (2000, 500), [9, 9, 9, 0])).unwrap();
        assert_eq!((logo.kind, size(&logo)), (Kind::Logo, (560, 140)));
        fs::write(dir.path().join("d.png"), "junk").unwrap();
        assert!(prepare(&dir.path().join("d.png")).is_err());
    }

    #[test]
    fn shows_how_it_will_be() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().to_owned();
        let paths = Paths { repo, private: p.clone(), wallpapers: p.clone(), settings: p.clone(), data: p.clone(), config: p.clone(), state: p.clone() };
        let ours = preview(&paths, None).unwrap();
        assert_eq!(ours.dimensions(), PREVIEW);
        let red = prepare(&made(&p, "a.jpg", (300, 900), [255, 0, 0, 255])).unwrap();
        let red = preview(&paths, Some(&red)).unwrap();
        // It reaches the edges, and is darker below.
        assert!(red.get_pixel(0, 0)[0] > 180 && ours.get_pixel(0, 0)[0] < 20);
        assert!(red.get_pixel(0, 299)[0] < 60);
    }
}

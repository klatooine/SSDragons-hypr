//! The colors of a theme taken from a picture.
//!
//! It works in OKLCH: lightness, strength and hue, as the eye sees them. The lightness of
//! each color is always the same, so the text is easy to read whatever the picture.

use std::{fs, path::Path, time::UNIX_EPOCH};

use crate::{
    Failure, Res,
    paths::{self, Paths},
    theme::{Color, Colors, Terminal, Theme},
};

/// Lightness, strength and hue in degrees.
type Lch = (f32, f32, f32);

fn to_lch(c: [u8; 3]) -> Lch {
    let [r, g, b] = c.map(|v| {
        let v = f32::from(v) / 255.0;
        if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    });
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let light = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
    let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let b = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
    (light, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0))
}

fn linear((light, strength, hue): Lch) -> [f32; 3] {
    let (a, b) = (strength * hue.to_radians().cos(), strength * hue.to_radians().sin());
    let l = (light + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (light - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (light - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s, -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s, -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s]
}

/// The closest color a screen can show: it gives up strength, never lightness or hue.
fn color(light: f32, mut strength: f32, hue: f32) -> Color {
    let mut rgb = linear((light, strength, hue));
    while strength > 0.0 && rgb.iter().any(|v| !(-0.001..=1.001).contains(v)) {
        strength -= 0.004;
        rgb = linear((light, strength.max(0.0), hue));
    }
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "between 0 and 255")]
    let [r, g, b] = rgb.map(|v| {
        let v = v.clamp(0.0, 1.0);
        let v = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (v * 255.0).round() as u8
    });
    Color { r, g, b, a: 0xff }
}

fn apart(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

const HUES: usize = 36;

/// The two hues that stand out the most and that of the shadows. With each, its strength.
fn hues(points: impl Iterator<Item = [u8; 3]>) -> [(f32, f32); 3] {
    let (mut lively, mut dark) = ([0.0_f32; HUES], (0.0_f32, 0.0_f32));
    let mut strongest = [0.0_f32; HUES];
    for p in points {
        let (light, strength, hue) = to_lch(p);
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a hue is between 0 and 360")]
        let n = (hue / 10.0) as usize % HUES;
        if light > 0.3 && strength > 0.04 {
            // What is strong counts much more than what is big.
            lively[n] += strength * strength * light;
            strongest[n] = strongest[n].max(strength);
        }
        if light < 0.45 {
            let r = hue.to_radians();
            dark = (dark.0 + strength * r.cos(), dark.1 + strength * r.sin());
        }
    }
    let near = |n: usize| lively[(n + HUES - 1) % HUES] * 0.5 + lively[n] + lively[(n + 1) % HUES] * 0.5;
    #[expect(clippy::cast_precision_loss, reason = "it is below 36")]
    let best = |far_from: Option<f32>| {
        (0..HUES)
            .map(|n| (n, n as f32 * 10.0 + 5.0))
            .filter(|(n, hue)| near(*n) > 0.0 && far_from.is_none_or(|f| apart(*hue, f) >= 50.0))
            .max_by(|a, b| near(a.0).total_cmp(&near(b.0)))
            .map(|(n, hue)| (hue, strongest[n].clamp(0.09, 0.16)))
    };
    // A picture without color gets a quiet blue.
    let first = best(None).unwrap_or((255.0, 0.07));
    let second = best(Some(first.0)).unwrap_or(((first.0 + 70.0) % 360.0, first.1 * 0.8));
    let shadow = if dark.0.hypot(dark.1) > 0.0 { dark.1.atan2(dark.0).to_degrees().rem_euclid(360.0) } else { first.0 };
    [first, second, (shadow, 0.025)]
}

fn colors([(first, strong), (second, strong2), (shadow, _)]: [(f32, f32); 3]) -> (Colors, Terminal) {
    // An alert always has to look like one.
    let alert = if apart(first, 45.0) < 35.0 { 15.0 } else { 45.0 };
    let line = color(0.46, 0.045, shadow);
    let c = Colors {
        bar: color(0.17, 0.022, shadow),
        panel: color(0.205, 0.025, shadow),
        window: color(0.185, 0.023, shadow),
        raised: color(0.32, 0.04, shadow),
        line,
        edge: color(0.8, strong2, second).with_alpha(0x40),
        text: color(0.95, 0.014, shadow),
        muted: color(0.81, 0.03, shadow),
        accent: color(0.81, strong, first),
        second: color(0.81, strong2, second),
        ink: color(0.19, 0.04, first),
        alert: color(0.75, 0.15, alert),
    };
    // Those of the terminal have to be the ones programs expect, in the same light.
    let ansi = [22.0, 148.0, 85.0, 250.0, 325.0, 200.0];
    let row = |black: Color, white: Color, light: f32| {
        let [r, g, y, b, m, c] = ansi.map(|h| color(light, 0.115, h));
        [black, r, g, y, b, m, c, white]
    };
    let t = Terminal { foreground: None, normal: row(color(0.27, 0.03, shadow), color(0.88, 0.02, shadow), 0.76), bright: row(color(0.55, 0.04, shadow), c.text, 0.85) };
    (c, t)
}

fn look(picture: &Path) -> Res<[(f32, f32); 3]> {
    let bad = |e: String| Failure(format!("{}: {e}", picture.display()));
    let mut reader = image::ImageReader::open(picture).and_then(image::ImageReader::with_guessed_format).map_err(|e| bad(e.to_string()))?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(16384), Some(16384));
    reader.limits(limits);
    let small = reader.decode().map_err(|e| bad(e.to_string()))?.thumbnail(160, 160).into_rgb8();
    Ok(hues(small.pixels().map(|p| p.0)))
}

/// What was found in a picture is kept: opening it again takes a while.
fn known(paths: &Paths, picture: &Path) -> Res<[(f32, f32); 3]> {
    let file = paths.state.join("palette.json");
    let data = fs::metadata(picture).ok();
    let changed = data.as_ref().and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let key = format!("1 {} {} {changed}", picture.display(), data.map_or(0, |m| m.len()));
    if let Some((k, found)) = fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<(String, [(f32, f32); 3])>(&t).ok())
        && k == key
    {
        return Ok(found);
    }
    let found = look(picture)?;
    // The login screen cannot write there, and it does not matter.
    if let Ok(text) = serde_json::to_string(&(key, found)) {
        let _ = paths::write_file(&file, &text);
    }
    Ok(found)
}

/// Paints the theme with the colors of that picture.
pub fn paint(paths: &Paths, theme: &mut Theme, picture: &Path) -> Res<()> {
    (theme.colors, theme.terminal) = colors(known(paths, picture)?);
    theme.windows.active_border = vec![theme.colors.accent, theme.colors.second];
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{apart, colors, hues, to_lch};
    use crate::theme::Color;

    fn contrast(a: Color, b: Color) -> f32 {
        let light = |c: Color| {
            let [r, g, b] = [c.r, c.g, c.b].map(|v| (f32::from(v) / 255.0).powf(2.2));
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn easy_to_read_whatever_the_picture() {
        let pictures: [&[[u8; 3]]; 6] = [&[[255, 0, 0], [20, 0, 0]], &[[0, 0, 255]], &[[250, 240, 30], [90, 80, 10]], &[[128, 128, 128]], &[[255, 255, 255]], &[[0, 200, 90], [200, 0, 220], [5, 5, 9]]];
        for p in pictures {
            let (c, t) = colors(hues(p.iter().copied()));
            for (what, a, b, least) in [
                ("text", c.text, c.panel, 10.0),
                ("muted", c.muted, c.raised, 5.0),
                ("accent", c.accent, c.panel, 6.0),
                ("ink", c.ink, c.accent, 6.0),
                ("ink on second", c.ink, c.second, 6.0),
                ("alert", c.alert, c.panel, 5.0),
            ] {
                assert!(contrast(a, b) >= least, "{what} of {p:?}: {}", contrast(a, b));
            }
            assert!(t.normal[1..].iter().all(|x| contrast(*x, c.window) > 5.0));
        }
    }

    #[test]
    fn takes_the_hues_of_the_picture() {
        let hue = |c: [u8; 3]| to_lch(c).2;
        let orange = std::iter::repeat_n([240, 120, 20], 40);
        let blue = std::iter::repeat_n([40, 90, 230], 25);
        let night = std::iter::repeat_n([10, 12, 30], 500);
        let [first, second, shadow] = hues(orange.chain(blue).chain(night));
        assert!(apart(first.0, hue([240, 120, 20])) < 12.0 || apart(first.0, hue([40, 90, 230])) < 12.0, "{first:?}");
        assert!(apart(first.0, second.0) > 50.0);
        assert!(apart(shadow.0, hue([10, 12, 30])) < 25.0, "{shadow:?}");
    }
}

//! The page that Settings, Printers prints to try one: the dragon of the terminal, what
//! computer this is and a strip with the inks. It is a PDF written by hand, with the letters
//! that every PDF reader brings, so it needs no other program.

use std::{fmt::Write, fs};

use jiff::Zoned;

use crate::{
    Res, at, hello,
    i18n::t,
    paths::Paths,
    theme::{Color, Theme},
};

/// An A4, in points. CUPS fits it to the paper there is.
const PAPER: (f32, f32) = (595.0, 842.0);
const MARGIN: f32 = 48.0;
/// A letter of Courier, for each point of its size.
const WIDE: f32 = 0.6;
/// More lines than these would reach the strip of inks.
const MOST: usize = 20;
/// Where the values start, in letters.
const KEY: usize = 16;

const WHITE: Color = Color { r: 0xff, g: 0xff, b: 0xff, a: 0xff };

/// The page for this printer, as a PDF.
pub fn page(paths: &Paths, theme: &Theme, printer: &str) -> Res<String> {
    let file = paths.repo.join("art/dragon/large.txt");
    let dragon = at(&file, fs::read_to_string(&file))?;
    let when = Zoned::now().strftime("%Y-%m-%d %H:%M").to_string();
    Ok(pdf(&draw(&dragon, theme, &format!("{}: {printer}, {when}", t("Test page")), &hello::about(theme))))
}

/// The same color, as dark as it takes to be seen on paper: those of the themes are for a
/// dark screen.
fn on_paper(mut c: Color, contrast: f32) -> Color {
    while c.contrast(WHITE) < contrast {
        let less = |v: u8| (f32::from(v) * 0.95) as u8;
        c = Color { r: less(c.r), g: less(c.g), b: less(c.b), ..c };
    }
    c
}

fn ink(c: Color) -> String {
    let [r, g, b] = [c.r, c.g, c.b].map(|v| f32::from(v) / 255.0);
    format!("{r:.3} {g:.3} {b:.3} rg ")
}

/// Text as a PDF wants it, in the alphabet of western Europe. Other letters come out as `?`.
fn words(text: &str) -> String {
    let mut out = String::from("(");
    for c in text.chars() {
        let code = match c {
            '(' | ')' | '\\' => {
                out.extend(['\\', c]);
                continue;
            }
            ' '..='~' => {
                out.push(c);
                continue;
            }
            '\u{a0}'..='\u{ff}' => c as u32,
            '€' => 0x80,
            '…' => 0x85,
            '‘' => 0x91,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            '•' => 0x95,
            '–' => 0x96,
            '—' => 0x97,
            '™' => 0x99,
            _ => u32::from(b'?'),
        };
        write!(out, "\\{code:03o}").expect("writing to a String cannot fail");
    }
    out + ")"
}

/// The first letters, with an ellipsis if there were more.
fn cut(text: &str, most: usize) -> String {
    if text.chars().count() <= most { text.to_owned() } else { text.chars().take(most.saturating_sub(1)).chain(['…']).collect() }
}

/// The orders that draw the page.
fn draw(dragon: &str, theme: &Theme, under: &str, about: &[(String, String)]) -> String {
    let c = &theme.colors;
    let (accent, black, gray) = (on_paper(c.accent, 4.5), Color { r: 0x1a, g: 0x1a, b: 0x1a, a: 0xff }, Color { r: 0x59, g: 0x59, b: 0x59, a: 0xff });
    let fits = |size: f32| ((PAPER.0 - 2.0 * MARGIN) / (size * WIDE)) as usize;
    let mut out = String::from("BT ");
    // Each text says where it goes from the corner of the page, and not from the one before.
    let put = |out: &mut String, font: &str, size: f32, x: f32, y: f32| write!(out, "/{font} {size} Tf 1 0 0 1 {x:.1} {y:.1} Tm ").expect("writing to a String cannot fail");

    let mut y = PAPER.1 - MARGIN - 16.0;
    put(&mut out, "B", 20.0, MARGIN, y);
    out += &format!("{}{} Tj\n", ink(accent), words(crate::NAME));
    y -= 16.0;
    put(&mut out, "R", 10.0, MARGIN, y);
    out += &format!("{}{} Tj\n", ink(gray), words(&cut(under, fits(10.0))));

    // The marks of fastfetch: 1 is the edge, 2 the body, 3 its light and 4 the eye. On paper
    // what stands out is the dark, so the light is the darkest.
    let inks = [on_paper(c.accent, 3.0), accent, on_paper(c.accent, 9.0), on_paper(c.second, 4.5)].map(ink);
    let (size, step) = (12.5, 14.0);
    y -= 24.0;
    out += &inks[0];
    for line in dragon.lines() {
        put(&mut out, "B", size, MARGIN + (PAPER.0 - 2.0 * MARGIN - 64.0 * size * WIDE) / 2.0, y);
        let mut pieces = line.split('$');
        out += &format!("{} Tj ", words(pieces.next().unwrap_or_default()));
        for piece in pieces {
            let (mark, rest) = piece.split_at_checked(1).unwrap_or_default();
            if let Some(ink) = mark.parse::<usize>().ok().and_then(|n| inks.get(n.checked_sub(1)?)) {
                out += ink;
            }
            out += &format!("{} Tj ", words(rest));
        }
        out.push('\n');
        y -= step;
    }

    y -= 14.0;
    let size = 10.5;
    for (key, value) in about.iter().take(MOST) {
        put(&mut out, "B", size, MARGIN, y);
        out += &format!("{}{} Tj ", ink(accent), words(&cut(key, KEY - 1)));
        put(&mut out, "R", size, MARGIN + KEY as f32 * size * WIDE, y);
        out += &format!("{}{} Tj\n", ink(black), words(&cut(value, fits(size) - KEY)));
        y -= 15.5;
    }
    out += "ET\n";

    // The four inks, the three that come from mixing them, and from light to dark.
    let pure = ["1 0 0 0", "0 1 0 0", "0 0 1 0", "0 0 0 1", "0 1 1 0", "1 0 1 0", "1 1 0 0"].map(str::to_owned);
    let all: Vec<String> = pure.into_iter().chain((1..=7).map(|n| format!("0 0 0 {:.2}", n as f32 / 8.0))).collect();
    let wide = (PAPER.0 - 2.0 * MARGIN) / all.len() as f32;
    for (n, color) in all.iter().enumerate() {
        out += &format!("{color} k {:.1} {MARGIN} {wide:.1} 20 re f\n", MARGIN + n as f32 * wide);
    }
    out
}

/// One page with that drawing.
fn pdf(drawing: &str) -> String {
    let font = |name: &str| format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>");
    let parts = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /R 4 0 R /B 5 0 R >> >> /Contents 6 0 R >>", PAPER.0, PAPER.1),
        font("Courier"),
        font("Courier-Bold"),
        format!("<< /Length {} >>\nstream\n{drawing}endstream", drawing.len()),
    ];
    let mut out = String::from("%PDF-1.4\n");
    let mut places = String::new();
    for (n, part) in parts.iter().enumerate() {
        places += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj\n{part}\nendobj\n", n + 1);
    }
    let (start, size) = (out.len(), parts.len() + 1);
    out + &format!("xref\n0 {size}\n0000000000 65535 f \n{places}trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n")
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use super::{MARGIN, MOST, WHITE, draw, on_paper, pdf, words};
    use crate::theme::Theme;

    #[test]
    fn letters() {
        assert_eq!(words(r"a (b) \ ñ … 龍"), r"(a \(b\) \\ \361 \205 \077)");
    }

    #[test]
    fn every_theme_on_paper() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dragon = fs::read_to_string(root.join("art/dragon/large.txt")).unwrap();
        let about = vec![("Graphics".to_owned(), "x".repeat(200)); MOST + 9];
        for dir in fs::read_dir(root.join("themes")).unwrap() {
            let Ok(text) = fs::read_to_string(dir.unwrap().path().join("theme.toml")) else { continue };
            let theme = Theme::parse(&text).unwrap();
            assert!(on_paper(theme.colors.accent, 4.5).contrast(WHITE) >= 4.5, "{}", theme.title);
            let drawing = draw(&dragon, &theme, "HP (Ana's)", &about);
            assert!(!drawing.contains('$') && drawing.is_ascii());
            // Nothing is written over the inks.
            let lowest = drawing.lines().filter(|l| l.contains(" Tm ")).flat_map(|l| l.split(" Tm").next()?.split(' ').next_back()?.parse::<f32>().ok()).fold(f32::MAX, f32::min);
            assert!(lowest > MARGIN + 20.0, "{lowest}");
            // Each part is where the table at the end says.
            let page = pdf(&drawing);
            let start: usize = page.lines().rev().nth(1).unwrap().parse().unwrap();
            assert!(page[start..].starts_with("xref"));
            for (n, line) in page[start..].lines().skip(3).take(6).enumerate() {
                assert!(page[line[..10].parse::<usize>().unwrap()..].starts_with(&format!("{} 0 obj", n + 1)));
            }
        }
    }
}

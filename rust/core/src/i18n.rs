//! The language of the desktop. The code is written in English, and each
//! `i18n/<language>.toml` pairs those same English texts with their translation.
//! Whatever a file leaves out is shown in English.

use std::{collections::HashMap, fs, sync::RwLock};

use crate::{Failure, Res, at, paths::Paths};

type Texts = HashMap<String, &'static str>;

/// The language in use and its texts.
static TEXTS: RwLock<Option<(String, Texts)>> = RwLock::new(None);

fn parse(toml: &str) -> Res<Texts> {
    let all: HashMap<String, String> = toml::from_str(toml).map_err(|e| Failure(e.to_string()))?;
    // They live as long as the program: there are few, and the language rarely changes.
    Ok(all.into_iter().map(|(k, v)| (k, &*Box::leak(v.into_boxed_str()))).collect())
}

/// The languages there are: English and one for each file.
pub fn all(paths: &Paths) -> Vec<String> {
    let files = fs::read_dir(paths.repo.join("i18n")).into_iter().flatten().flatten();
    let mut v: Vec<String> = files.filter_map(|f| Some(f.file_name().to_str()?.strip_suffix(".toml")?.to_owned())).collect();
    v.push("en".into());
    v.sort();
    v
}

/// Puts a language in use for the whole program.
pub fn load(paths: &Paths, language: &str) -> Res<()> {
    let texts = if language == "en" {
        None
    } else {
        let file = paths.repo.join("i18n").join(format!("{language}.toml"));
        Some(at(&file, fs::read_to_string(&file)).and_then(|t| parse(&t)).map_err(|e| Failure(format!("Language \"{language}\": {e}")))?)
    };
    let texts = texts.map(|t| (language.to_owned(), t));
    *TEXTS.write().unwrap_or_else(std::sync::PoisonError::into_inner) = texts;
    Ok(())
}

fn find(text: &str) -> Option<&'static str> {
    TEXTS.read().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref()?.1.get(text).copied()
}

/// `en`, `es`...
pub fn language() -> String {
    TEXTS.read().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().map_or_else(|| "en".to_owned(), |t| t.0.clone())
}

/// The text in the chosen language.
pub fn t(text: &'static str) -> &'static str {
    find(text).unwrap_or(text)
}

/// For texts that come from a file, such as the name of a theme.
pub fn tr(text: &str) -> String {
    find(text).unwrap_or(text).to_owned()
}

/// Fills the `{}` in order: `tf("{} of {} GB", &[&used, &total])`.
pub fn tf(text: &'static str, values: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::new();
    let mut values = values.iter();
    let mut pieces = t(text).split("{}");
    out.push_str(pieces.next().unwrap_or_default());
    for piece in pieces {
        if let Some(v) = values.next() {
            out.push_str(&v.to_string());
        }
        out.push_str(piece);
    }
    out
}

/// Whether decimals go after a comma (1.548,8) or a point (1,548.8).
pub fn decimal_comma() -> bool {
    t("decimal point") == "comma"
}

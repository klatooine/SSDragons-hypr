//! Months and days of the week, in the language in use.

use drg_core::i18n::t;

/// 0 is January.
pub fn month(n: usize) -> &'static str {
    match n {
        0 => t("January"),
        1 => t("February"),
        2 => t("March"),
        3 => t("April"),
        4 => t("May"),
        5 => t("June"),
        6 => t("July"),
        7 => t("August"),
        8 => t("September"),
        9 => t("October"),
        10 => t("November"),
        _ => t("December"),
    }
}

/// 0 is Monday.
pub fn weekday(n: usize) -> &'static str {
    match n {
        0 => t("Monday"),
        1 => t("Tuesday"),
        2 => t("Wednesday"),
        3 => t("Thursday"),
        4 => t("Friday"),
        5 => t("Saturday"),
        _ => t("Sunday"),
    }
}

//! The weather: today by hours, and the week.

use drg_core::{
    i18n::{t, tf},
    weather::{Sky, Weather},
};
use iced::{
    Alignment::Center,
    Length,
    widget::{column, container, row},
};
use jiff::civil::Date;
use shell::{
    icons::{self as ico, icon},
    look::{CONTROL, color},
    names::weekday,
};

use crate::{
    Message, Piece, Shell,
    panels::{gap, rule, weekday_index},
    settings::Section,
};

pub fn drawing(sky: Sky, day: bool) -> &'static [u8] {
    match (sky, day) {
        (Sky::Clear, true) => ico::SUN,
        (Sky::Clear, false) => ico::MOON,
        (Sky::Cloudy, true) => ico::SUN_CLOUD,
        (Sky::Cloudy, false) => ico::MOON_CLOUD,
        (Sky::Overcast, _) => ico::CLOUD,
        (Sky::Fog, _) => ico::FOG,
        (Sky::Rain, _) => ico::RAIN,
        (Sky::Snow, _) => ico::SNOW,
        (Sky::Storm, _) => ico::STORM,
    }
}

/// `-0` is no temperature.
pub fn degrees(v: f32) -> String {
    format!("{}°", v.round() as i32)
}

pub fn view(i: &Shell) -> Piece<'_> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let (Some(place), Some(w)) = (&i.e.settings.place, &i.weather) else {
        return container(e.label(t("There is no forecast now."), 16.0, c.muted, false)).padding(24).into();
    };
    let Weather { temp, feels, humidity, wind, sky, day, hours, days } = w;
    let city = e.piece(CONTROL).hover(color(c.raised)).on_press(Message::Settings(Section::Weather)).around(container(e.label(place.name.clone(), 19.0, c.text, true)).padding([4, 8]));
    let now = row![
        icon(drawing(*sky, *day), 58.0, color(c.accent)),
        e.label(degrees(*temp), 54.0, c.text, true),
        gap(),
        column![e.label(sky.name(), 17.0, c.text, true), e.label(tf("Feels like {}", &[&degrees(*feels)]), 15.0, c.muted, false), e.label(tf("Wind {} km/h", &[&wind.round()]), 15.0, c.muted, false), e.label(tf("Humidity {}%", &[&humidity.round()]), 15.0, c.muted, false)].align_x(iced::Alignment::End).spacing(3),
    ]
    .spacing(16)
    .align_y(Center);
    let rain = |p: f32| if p >= 10.0 { format!("{p:.0}%") } else { String::new() };
    // Every three hours: a whole day in eight columns.
    let hours = hours.iter().step_by(3).take(8).map(|h| {
        let inner = column![e.label(h.time.clone(), 14.0, c.muted, false), icon(drawing(h.sky, h.day), 24.0, color(c.text)), e.label(degrees(h.temp), 16.0, c.text, true), e.label(rain(h.rain), 13.0, c.second, false)];
        container(inner.spacing(6).align_x(Center)).center_x(Length::Fill).into()
    });
    let (low, high) = days.iter().fold((f32::MAX, f32::MIN), |(l, h), d| (l.min(d.min), h.max(d.max)));
    let week = days.iter().enumerate().map(|(n, d)| {
        let name = match d.date.parse::<Date>() {
            _ if n == 0 => t("Today"),
            Ok(date) => weekday(weekday_index(date)),
            Err(_) => "",
        };
        let span = (high - low).max(1.0);
        // Each day, a stretch of the range of the whole week.
        let (from, to) = (((d.min - low) / span * 100.0) as u16, ((d.max - low) / span * 100.0) as u16);
        let part = |n: u16| Length::FillPortion(n.max(1));
        let bar = row![container("").width(part(from)), container(e.meter(1.0, false, 6.0)).width(part(to.saturating_sub(from).max(8))), container("").width(part(100 - to.min(99)))].width(120).align_y(Center);
        row![
            container(e.label(name, 16.0, c.text, n == 0)).width(100),
            icon(drawing(d.sky, true), 22.0, color(c.text)),
            container(e.label(rain(d.rain), 14.0, c.second, false)).width(44),
            gap(),
            e.label(degrees(d.min), 16.0, c.muted, false),
            bar,
            container(e.label(degrees(d.max), 16.0, c.text, true)).width(34),
        ]
        .spacing(10)
        .align_y(Center)
        .height(34)
        .into()
    });
    let mut all = column![city, now, rule(i), row(hours), rule(i), column(week)].spacing(16).padding([22, 24]);
    if let Some(d) = days.first() {
        all = all.push(e.label(tf("Sunrise {} · Sunset {}", &[&d.sunrise, &d.sunset]), 14.0, c.muted, false));
    }
    all.into()
}

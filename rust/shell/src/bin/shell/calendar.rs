//! The calendar, with what the calendars of Thunderbird have for each day.

use std::sync::Arc;

use drg_core::{
    agenda::{Agenda, Event},
    i18n::{t, tf},
    paths::{Paths, write_file},
    theme,
};
use iced::{
    Alignment::Center,
    Color, Length, Task,
    alignment::Horizontal,
    widget::{Space, column, container, row},
};
use jiff::{ToSpan, civil::Date};
use shell::{
    look::{CONTROL, SMALL, Shape, color},
    names::{month, weekday},
    notices::Notice,
};

use crate::{
    Message, NOTICE_EVENTS, Piece, Shell, arrive,
    panels::{gap, list, rule, weekday_index},
};

/// How far ahead reminders are worked out, and how often.
const AHEAD: i64 = 30;
const EVERY: i64 = 3600;
/// Those missed while the computer was off, if they are not older than this.
const LATE: i64 = 12 * 3600;

pub struct Dates {
    agenda: Arc<Agenda>,
    /// What the month in view has.
    events: Vec<Event>,
    pub chosen: Option<Date>,
    /// When to tell, and what; and when this was worked out.
    upcoming: Vec<(i64, Event)>,
    worked_out: i64,
    /// Everything up to here has been told.
    told: i64,
    notices: u32,
}

impl Dates {
    pub fn load(paths: &Paths) -> Self {
        let now = jiff::Timestamp::now().as_second();
        let told = std::fs::read_to_string(paths.state.join("agenda-told")).ok().and_then(|t| t.trim().parse::<i64>().ok());
        Self { agenda: Arc::default(), events: Vec::new(), chosen: None, upcoming: Vec::new(), worked_out: 0, told: told.unwrap_or(now).clamp(now - LATE, now), notices: 0 }
    }

    pub fn set(&mut self, agenda: Arc<Agenda>) {
        (self.agenda, self.worked_out) = (agenda, 0);
    }
}

fn days(n: i64) -> jiff::Span {
    n.days()
}

/// The first day of the month in view.
fn first(i: &Shell) -> Option<Date> {
    let today = i.now.date();
    let months = i32::from(today.year()) * 12 + i32::from(today.month()) - 1 + i.month;
    Date::new(months.div_euclid(12) as i16, months.rem_euclid(12) as i8 + 1, 1).ok()
}

/// The Monday the six weeks in view start on.
fn start(first: Date) -> Date {
    first.saturating_sub(days(weekday_index(first) as i64))
}

/// Finds out what the month in view has.
pub fn look(i: &mut Shell) {
    let Some(first) = first(i) else { return };
    i.dates.chosen = (i.month == 0).then(|| i.now.date());
    let from = start(first);
    i.dates.events = i.dates.agenda.between(from, from.saturating_add(days(41)), i.now.time_zone());
}

/// Tells what is about to start.
pub fn remind(i: &mut Shell) -> Task<Message> {
    let now = i.now.timestamp().as_second();
    let d = &mut i.dates;
    if d.agenda.is_empty() {
        return Task::none();
    }
    if now - d.worked_out > EVERY {
        let today = i.now.date();
        let events = d.agenda.between(today, today.saturating_add(days(AHEAD)), i.now.time_zone());
        d.upcoming = events.into_iter().flat_map(|e| e.reminders.clone().into_iter().map(move |at| (at, e.clone()))).collect();
        d.worked_out = now;
    }
    let due: Vec<Event> = d.upcoming.iter().filter(|(at, e)| (d.told + 1..=now).contains(at) && e.end.timestamp().as_second() >= now - 60).map(|(_, e)| e.clone()).collect();
    d.told = now;
    if due.is_empty() {
        return Task::none();
    }
    let _ = write_file(&i.paths.state.join("agenda-told"), &now.to_string());
    let mut all = Vec::new();
    for e in due {
        i.dates.notices = (i.dates.notices + 1) % (NOTICE_EVENTS.end - NOTICE_EVENTS.start);
        let mut body = when(i, &e);
        if !e.place.is_empty() {
            body = format!("{body} · {}", e.place);
        }
        let notice = Notice { id: NOTICE_EVENTS.start + i.dates.notices, app: if e.calendar.is_empty() { t("Calendar").into() } else { e.calendar }, title: name(&e.title), body, urgente: false, lasts: Some(20_000), answers: false, fraction: None };
        all.push(arrive(i, notice));
    }
    Task::batch(all)
}

fn name(title: &str) -> String {
    if title.trim().is_empty() { t("Untitled").to_owned() } else { title.trim().to_owned() }
}

/// `today at 18:05`, `tomorrow`, `3 March at 10:00`.
fn when(i: &Shell, e: &Event) -> String {
    let (day, today) = (e.start.date(), i.now.date());
    let time = format!("{:02}:{:02}", e.start.hour(), e.start.minute());
    let date = || tf("{} {}", &[&day.day(), &month(day.month() as usize - 1)]);
    let tomorrow = today.saturating_add(days(1)) == day;
    match (e.all_day, day == today, tomorrow) {
        (true, true, _) => t("today").to_owned(),
        (true, _, true) => t("tomorrow").to_owned(),
        (true, ..) => date(),
        (false, true, _) => tf("today at {}", &[&time]),
        (false, _, true) => tf("tomorrow at {}", &[&time]),
        (false, ..) => tf("{} {} at {}", &[&day.day(), &month(day.month() as usize - 1), &time]),
    }
}

pub fn view(i: &Shell) -> Piece<'_> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let today = i.now.date();
    let Some(first) = first(i) else { return gap() };
    let jump = |t: &'static str, m: i32| e.button(container(e.label(t, 22.0, c.text, true)).center_x(44).center_y(44), false, Message::Month(m));

    let date = column![e.label(weekday(weekday_index(today)), 16.0, c.muted, false), e.label(tf("{} {}", &[&today.day(), &month(today.month() as usize - 1)]), 16.0, c.muted, false)].align_x(Horizontal::Right).spacing(3);
    let time = row![e.label(format!("{:02}:{:02}", i.now.hour(), i.now.minute()), 54.0, c.text, true), gap(), date].align_y(Center);
    let title = row![jump("‹", -1), container(e.label(format!("{} {}", month(first.month() as usize - 1), first.year()), 19.0, c.text, true)).center_x(Length::Fill), jump("›", 1)].align_y(Center);

    let mut grid = column![row(t("M T W T F S S").split(' ').map(|d| container(e.label(d, 15.0, c.muted, false)).center_x(Length::Fill).height(28).into()))].spacing(2);
    let start = start(first);
    let tint = |x: &Event| x.color.unwrap_or(c.accent);
    for week in 0..6 {
        let cells = (0..7).map(|d| {
            let day = start.saturating_add(days(week * 7 + d));
            let (is_today, chosen) = (day == today, i.dates.chosen == Some(day));
            let col = if is_today { c.ink } else if day.month() == first.month() { c.text } else { c.line };
            // A dot for each calendar that has something, three at most.
            let mut dots: Vec<theme::Color> = Vec::new();
            for x in i.dates.events.iter().filter(|x| x.is_on(day)) {
                if !dots.contains(&tint(x)) && dots.len() < 3 {
                    dots.push(tint(x));
                }
            }
            let dots = dots.into_iter().map(|d| e.piece(Shape(2.5, 0.0)).fill(color(if is_today { c.ink } else { d })).around(Space::new().width(5).height(5)));
            let n = column![e.label(day.day().to_string(), 17.0, col, is_today), container(row(dots).spacing(3)).height(5)].align_x(Horizontal::Center).spacing(1);
            let mut p = e.piece(CONTROL).fill(if is_today { color(c.accent) } else { Color::TRANSPARENT }).on_press(Message::Day(day));
            if !is_today {
                p = p.hover(color(c.raised));
            }
            if chosen {
                p = p.border(vec![color(c.accent)], 1.5);
            }
            p.around(container(n).center_x(Length::Fill).center_y(42))
        });
        grid = grid.push(row(cells).spacing(2));
    }
    let mut all = column![time, title, grid].spacing(18).padding([24, 26]);
    let (soon, away) = (i.dates.agenda.out_of_reach(true), i.dates.agenda.out_of_reach(false));
    let missing = !(soon.is_empty() && away.is_empty());
    let words = |text: String, c| e.label(text, 14.0, c, false).wrapping(iced::widget::text::Wrapping::WordOrGlyph).width(Length::Fill);
    if !soon.is_empty() {
        all = all.push(words(tf("Quit Thunderbird and open it again to see here: {}", &[&soon.join(", ")]), c.alert));
    }
    if !away.is_empty() {
        let how = t("In Thunderbird, right-click on it, Properties, and tick \"Offline Support\". Without that, it keeps its events to itself.");
        all = all.push(column![words(tf("Not shown here: {}", &[&away.join(", ")]), c.alert), words(how.to_owned(), c.muted)].spacing(4));
    }
    if i.dates.agenda.is_empty() && missing {
        return all.into();
    }
    if i.dates.agenda.is_empty() {
        return all.push(words(t("The calendars you add to Thunderbird show up here.").to_owned(), c.muted)).into();
    }
    if let Some(day) = i.dates.chosen {
        let head = if day == today { t("Today").to_owned() } else { format!("{} {}", weekday(weekday_index(day)), day.day()) };
        let mut rows = column![].spacing(6);
        let mut any = false;
        for x in i.dates.events.iter().filter(|x| x.is_on(day)) {
            any = true;
            rows = rows.push(event(i, x, day, tint(x)));
        }
        if !any {
            rows = rows.push(e.label(t("Nothing that day."), 15.0, c.muted, false));
        }
        all = all.push(rule(i)).push(e.label(head, 17.0, c.text, true)).push(list(i, rows, 220.0));
    }
    all.into()
}

fn event<'a>(i: &Shell, x: &Event, day: Date, tint: theme::Color) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let clock = |z: &jiff::Zoned| format!("{:02}:{:02}", z.hour(), z.minute());
    // One that comes from the day before, or goes on to the next, says only what is of this one.
    let hours = match (x.all_day, x.start.date() == day, x.end.date() == day) {
        (true, ..) | (_, false, false) => t("All day").to_owned(),
        (_, true, true) if x.start == x.end => clock(&x.start),
        (_, true, true) => format!("{} – {}", clock(&x.start), clock(&x.end)),
        (_, true, false) => tf("from {}", &[&clock(&x.start)]),
        (_, false, true) => tf("until {}", &[&clock(&x.end)]),
    };
    let about = if x.place.is_empty() { hours } else { format!("{hours} · {}", x.place) };
    let words = column![e.label(name(&x.title), 16.0, c.text, true), e.label(about, 14.0, c.muted, false)].spacing(2);
    let mark = e.piece(Shape(2.0, 0.0)).fill(color(tint)).around(Space::new().width(4).height(36));
    e.piece(SMALL).around(row![mark, container(words).width(Length::Fill).clip(true)].spacing(12).align_y(Center))
}

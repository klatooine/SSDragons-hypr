//! What opens from the bar or with the keyboard.

use iced::{
    Alignment::Center,
    Color, Length, Padding,
    alignment::Horizontal,
    widget::{Space, column, container, image, row, scrollable, svg, text_input},
};
use drg_core::{
    equalizer::{BANDS, Equalizer, MOST},
    i18n::{self, t, tf, tr},
    system::Watts,
};
use jiff::civil::Date;
use shell::{
    apps::{App, plain_text},
    clips::Clip,
    files,
    feeds::{INPUT, Level, OUTPUT},
    icons::{self as ico, icon},
    look::{CONTROL, SMALL, Shape, color},
    music::NowPlaying,
    names::month,
    notices::Notice,
};

use crate::{Message, Panel, Piece, Row, Shell, Shows, kept::Quiet};

pub fn view(i: &Shell, panel: Panel) -> Piece<'_> {
    // These two take the whole screen.
    let whole = match panel {
        Panel::Apps => Some(crate::grids::apps(i)),
        Panel::Workspaces => Some(crate::grids::workspaces(i)),
        _ => None,
    };
    if let Some(inner) = whole {
        return i.e.piece(Shape(0.0, 0.0)).fill(color(i.e.theme.colors.window).scale_alpha(0.72)).on_press(Message::Close).around(inner);
    }
    if panel == Panel::Switcher {
        return crate::switcher::view(i);
    }
    let (inner, side, top, width) = match panel {
        Panel::Launcher => (launcher(i), Horizontal::Center, 130.0, 600.0),
        Panel::Calendar => (crate::calendar::view(i), Horizontal::Center, 8.0, 400.0),
        Panel::System => (crate::gauges::system(i), Horizontal::Left, 8.0, 620.0),
        Panel::Weather => (crate::weather::view(i), Horizontal::Center, 8.0, 500.0),
        Panel::Sound => (sound(i), Horizontal::Right, 8.0, if i.advanced { 640.0 } else { 460.0 }),
        Panel::Settings => (crate::settings::view(i), Horizontal::Right, 8.0, 900.0),
        Panel::Power => (power(i), Horizontal::Center, 330.0, 800.0),
        Panel::Notices => (notices(i), Horizontal::Right, 8.0, 440.0),
        Panel::Battery => (crate::gauges::battery(i), Horizontal::Right, 8.0, 440.0),
        Panel::Wifi => (crate::connect::wifi(i), Horizontal::Right, 8.0, 420.0),
        Panel::Bluetooth => (crate::connect::bluetooth(i), Horizontal::Right, 8.0, 420.0),
        Panel::Netbird => (crate::connect::netbird(i), Horizontal::Right, 8.0, 420.0),
        Panel::Clipboard => (clips_panel(i), Horizontal::Center, 130.0, 640.0),
        Panel::Help => (help(i), Horizontal::Center, 24.0, 1080.0),
        Panel::Menu => (menu(i), Horizontal::Right, 8.0, 330.0),
        Panel::Apps | Panel::Workspaces | Panel::Switcher => (gap(), Horizontal::Center, 0.0, 0.0),
    };
    let card = container(container(i.e.card(inner)).max_width(width)).align_x(side).width(Length::Fill).height(Length::Fill).padding(Padding { top, left: 14.0, right: 14.0, bottom: 14.0 });
    // A click outside the panel closes it.
    i.e.piece(Shape(0.0, 0.0)).fill(color(i.e.theme.colors.window).scale_alpha(0.28)).on_press(Message::Close).around(card)
}

pub fn number(v: Option<f32>, u: &str) -> Option<String> {
    v.map(|v| format!("{v:.0}{u}"))
}

pub fn watts(i: &Shell) -> Option<String> {
    i.pulse.reading.watts.map(|v| match v {
        Watts::Real(w) => format!("{w:.0} W"),
        Watts::Estimated(w) => format!("≈{w:.0} W"),
    })
}

pub fn ratio(used: Option<u64>, total: Option<u64>) -> Option<f32> {
    Some(used? as f32 / (total? as f32).max(1.0))
}

pub fn gap<'a>() -> Piece<'a> {
    Space::new().width(Length::Fill).into()
}

pub fn field<'a>(i: &'a Shell, hint: &'static str) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let size = 21.0 * f32::from(e.theme.fonts.size) / 16.0;
    let (text, muted, accent) = (color(c.text), color(c.muted), color(c.accent));
    let field = text_input(hint, &i.q).id("search").on_input(Message::Typed).on_submit(Message::Submit).size(size).font(e.font(true)).padding(0).style(move |_, _| text_input::Style {
        background: Color::TRANSPARENT.into(),
        border: iced::Border::default(),
        icon: muted,
        placeholder: muted,
        value: text,
        selection: accent.scale_alpha(0.4),
    });
    let field = row![icon(ico::MAGNIFIER, 21.0, accent), field].spacing(14).align_y(Center).padding([0, 22]).height(60);
    e.piece(CONTROL).fill(color(c.raised)).around(field)
}

/// A line to type in, inside a panel.
pub fn entry<'a>(i: &Shell, id: &'static str, hint: &'static str, value: &str, secret: bool, on_input: impl Fn(String) -> Message + 'a, on_submit: Message) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let (text, muted, accent) = (color(c.text), color(c.muted), color(c.accent));
    let line = text_input(hint, value).id(id).secure(secret).on_input(on_input).on_submit(on_submit).size(16.0 * f32::from(e.theme.fonts.size) / 16.0).font(e.font(false)).padding(0).style(move |_, _| text_input::Style {
        background: Color::TRANSPARENT.into(),
        border: iced::Border::default(),
        icon: muted,
        placeholder: muted,
        value: text,
        selection: accent.scale_alpha(0.4),
    });
    e.piece(CONTROL).fill(color(c.panel)).border(vec![color(c.line)], 1.0).around(container(line).padding([0, 14]).center_y(42))
}

pub fn app_icon<'a>(i: &Shell, a: &App, size: f32) -> Piece<'a> {
    let Some(r) = &a.icon else { return container(icon(ico::DOT, 20.0, color(i.e.theme.colors.muted))).center_x(size).center_y(size).into() };
    match i.app_photos.get(r) {
        Some(h) => image(h.clone()).width(size).height(size).into(),
        None => svg(svg::Handle::from_path(r)).width(size).height(size).into(),
    }
}

fn launcher(i: &Shell) -> Piece<'_> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let mut all = column![field(i, t("Search apps and files, or calculate"))].spacing(10).padding(14);
    let mut list = column![].spacing(2);
    let rows = crate::rows(i);
    // The files take a moment longer than the rest.
    let looked = i.files.0 == i.q || !files::is_enough(&i.q);
    if rows.is_empty() && looked && !i.apps.is_empty() {
        list = list.push(container(e.label(t("Nothing by that name. Try \"15 in to cm\" or \"20% of 350\"."), 16.0, c.muted, false)).padding([14, 22]));
    }
    let mut has_files = false;
    for (n, r) in rows.into_iter().enumerate() {
        let checked = n == i.chosen;
        let back = if checked { color(c.raised) } else { Color::TRANSPARENT };
        let line = |inner| container(inner).padding([0, 18]).width(Length::Fill).center_y(50).clip(true);
        let piece = e.piece(CONTROL).fill(back).hover(color(c.raised));
        match r {
            Row::Sum(r) => {
                let hint = e.label(if checked { t("Enter to copy") } else { "" }, 16.0, c.muted, false);
                all = all.push(row![e.label(r, 44.0, c.accent, true), gap(), hint].align_y(Center).padding([4, 22]));
            }
            Row::App(a) => {
                let inner = row![app_icon(i, &a, 30.0), e.label(a.name.clone(), 18.0, c.text, true)].spacing(14).align_y(Center);
                list = list.push(piece.on_press(Message::Launch(a)).around(line(inner)));
            }
            Row::Option(o) => {
                let words = column![e.label(o.name(), 16.0, c.text, true), e.label(format!("{} › {}", t("Settings"), o.section().name()), 13.0, c.muted, false)].spacing(1);
                let inner = row![container(icon(ico::GEAR, 22.0, color(c.accent))).center_x(30), words].spacing(14).align_y(Center);
                list = list.push(piece.on_press(Message::Option(o)).around(line(inner)));
            }
            Row::File(f) => {
                if !std::mem::replace(&mut has_files, true) {
                    list = list.push(container(e.label(t("Files and folders"), 14.0, c.accent, true)).padding(Padding { top: 8.0, bottom: 4.0, left: 18.0, right: 18.0 }));
                }
                let drawing = container(icon(if f.folder { ico::FOLDER } else { ico::PAGE }, 22.0, color(c.accent))).center_x(30);
                let one_line = iced::widget::text::Wrapping::None;
                let words = column![e.label(f.name.clone(), 16.0, c.text, true).wrapping(one_line), e.label(f.place.clone(), 13.0, c.muted, false).wrapping(one_line)].spacing(1);
                let inner = row![drawing, words].spacing(14).align_y(Center);
                list = list.push(piece.on_press(Message::OpenFile(f.clone())).other(Message::ShowFile(f)).around(line(inner)));
            }
        }
    }
    all = all.push(list);
    if has_files {
        all = all.push(container(e.label(t("Right click shows a file in its folder"), 14.0, c.muted, false)).padding([0, 18]));
    }
    all.into()
}

/// 0 is Monday.
pub fn weekday_index(d: Date) -> usize {
    d.weekday().to_monday_zero_offset() as usize
}

pub fn on_off<'a>(i: &Shell, on: bool, m: Message) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let text = container(e.label(if on { t("On") } else { t("Off") }, 16.0, if on { c.ink } else { c.text }, true)).center_x(70).center_y(40);
    e.button(text, on, m)
}

/// The name, the figure and the slider of a volume, with its mute button beside it.
fn level<'a>(i: &Shell, name: &'static str, which: &'static str, l: Level) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let drawing = match (which == INPUT, l.muted) {
        (false, false) => ico::VOLUME,
        (false, true) => ico::SPEAKER_OFF,
        (true, false) => ico::MIC,
        (true, true) => ico::MIC_OFF,
    };
    let mute = container(icon(drawing, 20.0, color(if l.muted { c.ink } else { c.text }))).center_x(46).center_y(46);
    let head = row![e.label(name, 16.0, c.text, false), gap(), e.label(if l.muted { t("Muted").to_owned() } else { format!("{:.0}", l.volume * 100.0) }, 16.0, c.text, false)];
    let slider = column![head, e.slider(l.volume, move |v| Message::Volume(which, v))].spacing(2);
    row![e.button(mute, l.muted, Message::Mute(which)), slider].spacing(16).align_y(Center).into()
}

fn playing<'a>(i: &Shell, s: &NowPlaying) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let media_button = |d: &'static [u8], what: &'static str, active: bool| e.button(container(icon(d, 18.0, color(if active { c.ink } else { c.text }))).center_x(44).center_y(44), active, Message::Control(what));
    let title = if s.title.is_empty() { t("Untitled").to_owned() } else { s.title.clone() };
    let mut words = column![e.label(title, 17.0, c.text, true)].spacing(3);
    if !s.artist.is_empty() {
        words = words.push(e.label(s.artist.clone(), 15.0, c.muted, false));
    }
    let buttons = row![media_button(ico::PREVIOUS, "Previous", false), media_button(if s.playing { ico::PAUSE } else { ico::PLAY }, "PlayPause", true), media_button(ico::NEXT, "Next", false)].spacing(6);
    row![container(words).width(Length::Fill).clip(true), buttons].spacing(16).align_y(Center).into()
}

/// Every place the sound can come out of, or in from.
fn devices<'a>(i: &'a Shell, input: bool) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let rows = i.devices.iter().filter(|d| d.input == input).map(|d| {
        let mark: Piece<'_> = if d.in_use { icon(ico::CHECK, 16.0, color(c.accent)) } else { Space::new().width(16).into() };
        let cells = row![mark, container(e.label(d.label.clone(), 15.0, if d.in_use { c.accent } else { c.text }, d.in_use)).width(Length::Fill).clip(true)].spacing(12).align_y(Center).padding([0, 14]).height(40);
        e.piece(CONTROL).fill(if d.in_use { color(c.raised) } else { Color::TRANSPARENT }).hover(color(c.raised)).on_press(Message::UseDevice(d.clone())).around(cells)
    });
    column(rows).spacing(2).into()
}

fn equalizer(i: &Shell) -> Piece<'_> {
    let name = |e| match e {
        Equalizer::Flat => t("Flat"),
        Equalizer::Natural => t("Natural"),
        Equalizer::Bass => t("Bass"),
        Equalizer::Rock => t("Rock"),
        Equalizer::Pop => t("Pop"),
        Equalizer::Voice => t("Voice"),
        Equalizer::Custom => t("Custom"),
    };
    let (e, c) = (&i.e, &i.e.theme.colors);
    let now = e.settings.equalizer;
    let button = |which: &Equalizer| {
        let on = *which == now;
        e.button(container(e.label(name(*which), 16.0, if on { c.ink } else { c.text }, true)).center_x(Length::Fill).center_y(42), on, Message::Equalizer(*which))
    };
    // With the bands hidden, the one made by hand shows as the button that opens them.
    let mine = now == Equalizer::Custom && !i.advanced;
    let more = format!("{} {}", if i.advanced { "\u{2212}" } else { "+" }, t("Advanced"));
    let more = e.button(container(e.label(more, 15.0, if mine { c.ink } else { c.text }, true)).padding([0, 14]).center_y(34), mine, Message::Advanced);
    let head = row![e.label(t("Equalizer"), 16.0, c.text, false), gap(), more].align_y(Center);
    if i.advanced {
        return column![head, row(Equalizer::ALL.iter().map(button)).spacing(8), bands(i)].spacing(10).into();
    }
    let rows = Equalizer::ALL[..6].chunks(3).map(|three| row(three.iter().map(button)).spacing(8).into());
    column![head, column(rows).spacing(8)].spacing(8).into()
}

/// What each band goes up or down, and its frequency below.
fn bands(i: &Shell) -> Piece<'_> {
    let (e, c, s) = (&i.e, &i.e.theme.colors, &i.e.settings);
    let local = |n: String| if i18n::decimal_comma() { n.replace('.', ",") } else { n };
    let all = BANDS.iter().zip(s.equalizer.gains(&s.equalizer_bands)).enumerate().map(|(n, (hertz, gain))| {
        let figure = if gain == 0.0 { "0".to_owned() } else { local(format!("{gain:+}")) };
        let hertz = if *hertz < 1000 { hertz.to_string() } else { local(format!("{}k", f32::from(*hertz) / 1000.0)) };
        let fader = e.fader(gain as f32, MOST as f32, move |gain| Message::Band(n, f64::from(gain)));
        column![e.label(figure, 12.0, if gain == 0.0 { c.muted } else { c.text }, false), fader, e.label(hertz, 12.0, c.muted, false)].spacing(4).align_x(Center).width(Length::Fill).into()
    });
    row(all).into()
}

fn sound(i: &Shell) -> Piece<'_> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let mut all = column![].spacing(22).padding(24);
    if let Some(s) = &i.now_playing {
        all = all.push(playing(i, s)).push(rule(i));
    }
    all = all.push(column![level(i, t("Output"), OUTPUT, i.sound.output), devices(i, false), equalizer(i)].spacing(12)).push(rule(i));
    all.push(match i.sound.input {
        Some(l) => column![level(i, t("Input"), INPUT, l), devices(i, true)].spacing(12),
        None => column![e.label(t("There is no microphone."), 16.0, c.muted, false)],
    })
    .into()
}

pub fn rule<'a>(i: &Shell) -> Piece<'a> {
    let c = color(i.e.theme.colors.line);
    container(Space::new().width(Length::Fill).height(1)).style(move |_| container::Style::default().background(c)).into()
}

/// A way to leave the computer: its name, that in English, its drawing and its command.
pub struct Exit(&'static str, &'static str, &'static [u8], pub &'static [&'static str]);

const EXITS: usize = 5;

fn exits() -> [Exit; EXITS] {
    [
        Exit(t("Lock"), "Lock", ico::PADLOCK, &["drg", "lock"]),
        Exit(t("Log out"), "Log out", ico::LOG_OUT, &["drg", "logout"]),
        Exit(t("Suspend"), "Suspend", ico::MOON, &["systemctl", "suspend"]),
        Exit(t("Restart"), "Restart", ico::RESTART, &["systemctl", "reboot"]),
        Exit(t("Shut down"), "Shut down", ico::POWER, &["systemctl", "poweroff"]),
    ]
}

/// Those with a word that starts as what was typed. The English names work in any
/// language, but only when none of the names in view does.
pub fn matching_exits(q: &str) -> Vec<Exit> {
    let q = plain_text(q.trim());
    let starts = |name: &str| {
        let name = plain_text(name);
        name.starts_with(&q) || name.split(' ').any(|word| word.starts_with(&q))
    };
    let in_view: Vec<_> = exits().into_iter().filter(|x| starts(x.0)).collect();
    if in_view.is_empty() { exits().into_iter().filter(|x| starts(x.1)).collect() } else { in_view }
}

fn power(i: &Shell) -> Piece<'_> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let hits = matching_exits(&i.q);
    let options: Piece<'_> = if hits.is_empty() {
        container(e.label(t("There is no option by that name."), 16.0, c.muted, false)).center_x(Length::Fill).center_y(112).into()
    } else {
        // Each one stays as wide as when they are all there.
        row((0..EXITS).map(|n| {
            let Some(&Exit(name, _, drawing, command)) = hits.get(n) else { return gap() };
            let chosen = n == i.chosen;
            let ink = if chosen { c.ink } else { c.text };
            let inner = column![icon(drawing, 30.0, color(ink)), e.label(name, 18.0, ink, true)].spacing(12).align_x(Center);
            e.button(container(inner).center_x(Length::Fill).center_y(112), chosen, Message::Session(command))
        }))
        .spacing(10)
        .into()
    };
    column![field(i, t("Type what to do")), options].spacing(12).padding(16).into()
}

pub fn list<'a>(i: &Shell, inner: impl Into<Piece<'a>>, height: f32) -> Piece<'a> {
    list_called(i, "list", inner, height)
}

/// The same, with a name to scroll it by.
pub fn list_called<'a>(i: &Shell, id: &'static str, inner: impl Into<Piece<'a>>, height: f32) -> Piece<'a> {
    let (knob, rule) = (color(i.e.theme.colors.line), scrollable::Scrollbar::new().width(6).scroller_width(6).spacing(8));
    let l = scrollable(inner).id(id).direction(scrollable::Direction::Vertical(rule)).style(move |t, e| {
        let mut s = scrollable::default(t, e);
        s.container = container::Style::default();
        s.vertical_rail.background = None;
        s.vertical_rail.border = iced::Border::default();
        s.vertical_rail.scroller = scrollable::Scroller { background: knob.into(), border: iced::Border::default() };
        s
    });
    container(l).max_height(height).into()
}

pub fn small_button<'a>(i: &Shell, t: &'static str, active: bool, m: Message) -> Piece<'a> {
    let c = &i.e.theme.colors;
    i.e.button(container(i.e.label(t, 16.0, if active { c.ink } else { c.text }, true)).padding([0, 15]).center_y(42), active, m)
}

/// A notification, in its toast or in the list.
pub fn notice<'a>(i: &Shell, a: &Notice, when: Option<String>) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let who = if a.app.is_empty() { t("Notification").to_owned() } else { a.app.clone() };
    let head = row![e.label(who, 14.0, if a.urgente { c.alert } else { c.accent }, true), gap(), e.label(when.unwrap_or_default(), 14.0, c.muted, false)].align_y(Center);
    let mut all = column![head, container(e.label(a.title.clone(), 17.0, c.text, true)).clip(true)].spacing(3);
    if let Some(p) = a.fraction {
        all = all.push(container(e.meter(f32::from(p) / 100.0, false, 10.0)).padding([8, 0]));
    } else if !a.body.is_empty() {
        all = all.push(container(e.label(a.body.clone(), 15.0, c.muted, false).wrapping(iced::widget::text::Wrapping::WordOrGlyph)).max_height(48).clip(true));
    }
    all.width(Length::Fill).into()
}

/// The ones that just arrived, in their own window at the top right.
pub fn toasts(i: &Shell) -> Piece<'_> {
    let c = &i.e.theme.colors;
    let stack = i.notices.iter().filter(|a| a.until.is_some()).take(crate::MAX_TOASTS).map(|a| {
        let border = if a.notice.urgente { c.alert } else { c.edge };
        let wallpaper = i.e.translucent(c.panel);
        let inner = container(notice(i, &a.notice, None)).padding([13, 20]).height(crate::TOAST_HEIGHT);
        let mut p = i.e.piece(Shape(20.0, 14.0)).fill(wallpaper).border(vec![color(border)], 1.0).on_press(Message::ClickNotice(a.notice.id)).other(Message::DismissNotice(a.notice.id));
        // Those that wait for a click have no time to show.
        if let (Some(Some(end)), Some(ms)) = (a.until, a.notice.lasts) {
            p = p.timer(end, std::time::Duration::from_millis(ms), color(if a.notice.urgente { c.alert } else { c.accent }));
        }
        p.around(inner)
    });
    iced::widget::Column::with_children(stack).spacing(crate::TOAST_GAP).into()
}

fn notices(i: &Shell) -> Piece<'_> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let head = row![e.sign(t("Notifications"), 21.0, c.text, true), gap()].push((!i.notices.is_empty()).then(|| small_button(i, t("Clear"), false, Message::ClearNotices))).align_y(Center);
    let state = match i.quiet.until() {
        Some(s) => {
            let at = jiff::Timestamp::from_second(s).unwrap_or_default().to_zoned(i.now.time_zone().clone());
            tf("Until {}", &[&format!("{:02}:{:02}", at.hour(), at.minute())])
        }
        None if i.quiet.is_on() => t("Only the urgent ones pop up.").to_owned(),
        None => String::new(),
    };
    let quiet = |name: &'static str, on: bool, to: Quiet| small_button(i, name, on, Message::Quiet(if on { Quiet::Off } else { to }));
    let quiet = column![
        row![e.label(t("Do not disturb"), 16.0, c.text, false), gap(), e.label(state, 14.0, c.muted, false)].align_y(Center),
        row![
            quiet(t("1 hour"), matches!(i.quiet, Quiet::Hour(_)), Quiet::hour(&i.now)),
            quiet(t("Until the morning"), matches!(i.quiet, Quiet::Morning(_)), Quiet::morning(&i.now)),
            quiet(t("Until I say so"), i.quiet == Quiet::Always, Quiet::Always),
        ]
        .spacing(8),
    ]
    .spacing(10);
    let head = column![head, quiet, rule(i)].spacing(16);
    if i.notices.is_empty() {
        return column![head, e.label(t("Nothing new here."), 16.0, c.muted, false)].spacing(16).padding(22).into();
    }
    // By application, that of the newest one first.
    let mut groups: Vec<(&str, Vec<&crate::Kept>)> = Vec::new();
    for a in &i.notices {
        match groups.iter_mut().find(|(app, _)| *app == a.notice.app) {
            Some((_, all)) => all.push(a),
            None => groups.push((&a.notice.app, vec![a])),
        }
    }
    let mut all = column![].spacing(18);
    for (app, group) in groups {
        let name = if app.is_empty() { t("Notification") } else { app };
        let bin = e.piece(SMALL).hover(color(c.raised)).on_press(Message::ClearApp(app.to_owned())).around(container(icon(ico::CLOSE, 15.0, color(c.muted))).padding(6));
        let mut rows = column![row![e.label(name, 15.0, c.accent, true), gap(), bin].align_y(Center).padding([0, 6])].spacing(6);
        for a in group {
            let inner = container(kept(i, a)).padding([12, 16]);
            rows = rows.push(e.piece(CONTROL).fill(color(c.raised)).hover(color(c.line)).on_press(Message::ClickNotice(a.notice.id)).other(Message::DismissNotice(a.notice.id)).around(inner));
        }
        all = all.push(rows);
    }
    column![head, list(i, all, 560.0)].spacing(16).padding(22).into()
}

/// One of the list, under the name of its application.
fn kept<'a>(i: &Shell, a: &crate::Kept) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let time = format!("{:02}:{:02}", a.arrived_at.hour(), a.arrived_at.minute());
    let when = if a.arrived_at.date() == i.now.date() { time } else { format!("{} {} {time}", a.arrived_at.day(), month(a.arrived_at.month() as usize - 1).chars().take(3).collect::<String>()) };
    let title = container(e.label(a.notice.title.clone(), 17.0, if a.notice.urgente { c.alert } else { c.text }, true).wrapping(iced::widget::text::Wrapping::WordOrGlyph)).width(Length::Fill).max_height(46).clip(true);
    let mut all = column![row![title, e.label(when, 14.0, c.muted, false)].spacing(12).align_y(Center)].spacing(3);
    if !a.notice.body.is_empty() {
        all = all.push(container(e.label(a.notice.body.clone(), 15.0, c.muted, false).wrapping(iced::widget::text::Wrapping::WordOrGlyph)).max_height(64).clip(true));
    }
    all.width(Length::Fill).into()
}

pub fn matching_clips(i: &Shell) -> Vec<&Clip> {
    let q = i.q.to_lowercase();
    i.clips.iter().filter(|c| c.text.to_lowercase().contains(&q)).take(40).collect()
}

fn clips_panel(i: &Shell) -> Piece<'_> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let mut rows = column![].spacing(2);
    let hits = matching_clips(i);
    if hits.is_empty() {
        rows = rows.push(container(e.label(t("What you copy will show up here."), 16.0, c.muted, false)).padding([14, 22]));
    }
    for (n, x) in hits.into_iter().enumerate() {
        let t = container(e.label(x.text.clone(), 16.0, if x.picture { c.accent } else { c.text }, false)).padding([0, 22]).width(Length::Fill).center_y(44).clip(true);
        rows = rows.push(e.piece(CONTROL).fill(if n == i.chosen { color(c.raised) } else { Color::TRANSPARENT }).hover(color(c.raised)).on_press(Message::Paste(x.clone())).other(Message::ForgetClip(x.clone())).around(t));
    }
    let footer = row![e.label(t("Click to copy again · right click to delete"), 14.0, c.muted, false), gap(), small_button(i, t("Clear"), false, Message::ClearClips)].align_y(Center).padding([0, 8]);
    column![field(i, t("Search the clipboard")), list(i, rows, 440.0), footer].spacing(10).padding(14).into()
}

/// It comes from the shortcuts themselves, so it is never out of date.
fn help(i: &Shell) -> Piece<'_> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let mut columns = [column![].spacing(20).width(Length::Fill), column![].spacing(20).width(Length::Fill)];
    let mut length = [0usize; 2];
    // Those of the touchpad come from the settings.
    let swipes = i.touchpad.then(|| ("Touchpad".to_owned(), crate::grids::swipes(i)));
    let mut groups: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for a in crate::all_shortcuts(i) {
        let Some(keys) = a.shown(&i.e.settings.shortcuts) else { continue };
        let cells = (if a.file().is_some() { a.what.clone() } else { tr(&a.what) }, keys);
        match groups.iter_mut().find(|(g, _)| *g == a.group) {
            Some((_, rows)) => rows.push(cells),
            None => groups.push((a.group.clone(), vec![cells])),
        }
    }
    for (group, rows) in groups.into_iter().chain(swipes) {
        let n = usize::from(length[1] < length[0]);
        length[n] += rows.len() + 2;
        let mut g = column![e.label(tr(&group), 17.0, c.accent, true)].spacing(8);
        for (what, keys) in rows {
            g = g.push(row![e.label(what, 15.0, c.text, false), gap(), e.label(keys, 15.0, c.muted, false)].spacing(12));
        }
        columns[n] = std::mem::replace(&mut columns[n], column![]).push(g);
    }
    let [a, b] = columns;
    column![e.sign(t("Shortcuts"), 21.0, c.text, true), list(i, row![a, b].spacing(40).padding(Padding { right: 14.0, ..Padding::ZERO }), 700.0)].spacing(18).padding(28).into()
}

fn menu(i: &Shell) -> Piece<'_> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let Some((icon, options)) = &i.menu else { return gap() };
    let mut all = column![].spacing(2).padding(12);
    for o in options {
        if o.rule {
            all = all.push(container(rule(i)).padding([6, 10]));
            continue;
        }
        let col = if o.active { c.text } else { c.muted };
        let mark = if o.checked { e.label("✓", 16.0, c.accent, true) } else { e.label("", 16.0, c.accent, true) };
        let t = container(row![e.label(o.text.clone(), 16.0, col, false), gap(), mark]).padding(Padding { left: 14.0 + 16.0 * f32::from(o.level), right: 14.0, ..Padding::ZERO }).width(Length::Fill).center_y(38).clip(true);
        let mut p = e.piece(CONTROL);
        if o.active {
            p = p.hover(color(c.raised)).on_press(Message::ChooseMenu(icon.clone(), o.id));
        }
        all = all.push(p.around(t));
    }
    list(i, all, 700.0)
}

/// The volume or the brightness, for a moment, at the bottom center.
pub fn osd(i: &Shell, shows: Shows) -> Piece<'_> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    if let Shows::Quiet(on) = shows {
        let cells = row![icon(if on { ico::BELL_OFF } else { ico::BELL }, 22.0, color(c.text)), e.label(if on { t("Do not disturb") } else { t("Notifications on") }, 17.0, c.text, true)].spacing(16).align_y(Center).padding([0, 22]).height(Length::Fill);
        return e.piece(Shape(28.0, 16.0)).fill(e.translucent(c.panel)).border(vec![color(c.edge)], 1.0).around(cells);
    }
    let input = i.sound.input.unwrap_or_default();
    let (drawing, v) = match shows {
        Shows::Brightness(b) => (ico::SUN, f32::from(b) / 100.0),
        Shows::Input if input.muted => (ico::MIC_OFF, 0.0),
        Shows::Input => (ico::MIC, input.volume),
        Shows::Output if i.sound.output.muted => (ico::SPEAKER_OFF, 0.0),
        Shows::Output | Shows::Quiet(_) => (ico::VOLUME, i.sound.output.volume),
    };
    let n = container(e.label(format!("{:.0}", v * 100.0), 17.0, c.text, true)).width(36).align_x(Horizontal::Right);
    let cells = row![icon(drawing, 22.0, color(c.text)), e.meter(v, false, 12.0), n].spacing(16).align_y(Center).padding([0, 22]).height(Length::Fill);
    e.piece(Shape(28.0, 16.0)).fill(e.translucent(c.panel)).border(vec![color(c.edge)], 1.0).around(cells)
}

#[cfg(test)]
mod tests {
    use super::{EXITS, matching_exits};
    use drg_core::{i18n, paths::Paths};

    fn names(q: &str) -> Vec<&'static str> {
        matching_exits(q).iter().map(|x| x.1).collect()
    }

    #[test]
    fn typing_leaves_the_options_that_match() {
        assert_eq!(names("").len(), EXITS);
        assert_eq!((names("res"), names(" RES ")), (vec!["Restart"], vec!["Restart"]));
        assert_eq!((names("s"), names("out"), names("shut d")), (vec!["Suspend", "Shut down"], vec!["Log out"], vec!["Shut down"]));
        assert!(names("estart").is_empty() && names("xyz").is_empty());
        // In Spanish, and the English names when no other matches.
        let mut paths = Paths::from_env().unwrap();
        paths.repo = concat!(env!("CARGO_MANIFEST_DIR"), "/../..").into();
        i18n::load(&paths, "es").unwrap();
        let spanish = [names("rei"), names("sesion"), names("s"), names("res")];
        i18n::load(&paths, "en").unwrap();
        assert_eq!(spanish, [vec!["Restart"], vec!["Log out"], vec!["Log out", "Suspend"], vec!["Restart"]]);
    }
}

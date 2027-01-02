//! The bar at the top.

use iced::{
    Alignment::{Center, End},
    Color, Length, Padding,
    widget::{Space, column, container, image, responsive, row, stack, svg},
};
use shell::{
    tray::Picture,
    look::{SMALL, Shape, color},
    icons::{self as ico, icon},
    names::{month, weekday},
    feeds::Network,
    headset,
    power::Profile,
};

use crate::{BAR_HEIGHT, Shell, Message, Panel, Piece, gauges::{Tab, memory_short, power_button}, panels::{weekday_index, gap, number, ratio}, settings::Section, weather::{degrees, drawing}};

/// On a screen narrower than this, one that is on its side most of the time, not everything fits.
const NARROW: f32 = 1250.0;

pub fn bar(i: &Shell) -> Piece<'_> {
    responsive(|room| fitted(i, room.width < NARROW)).into()
}

fn fitted(i: &Shell, narrow: bool) -> Piece<'_> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    // On a bar as bright as an orange one, red would not be seen.
    let warning = if c.alert.contrast(c.bar) < 3.0 { c.accent } else { c.alert };
    let size = 15.0;
    let button = |drawing: &'static [u8], extra: Option<String>, m: Message| -> Piece<'_> {
        let mut cells = row![icon(drawing, 19.0, color(c.text))].spacing(6).align_y(Center);
        if let Some(t) = extra {
            cells = cells.push(e.sign(t, size, c.text, false));
        }
        let inner = container(cells).padding([0, 8]).center_y(BAR_HEIGHT as f32 - 10.0);
        container(e.piece(SMALL).hover(color(c.raised)).on_press(m).around(inner)).center_y(BAR_HEIGHT as f32).into()
    };
    // That of something wireless, on the way to its page.
    let level = |drawing: &'static [u8], percent: u8, charging: bool, to: Section| -> Piece<'_> {
        let col = if percent <= 15 && !charging { warning } else { c.text };
        let cells = row![icon(drawing, 19.0, color(col)), e.sign(format!("{percent}%"), size, col, false)].push(charging.then(|| icon(ico::BOLT, 15.0, color(col)))).spacing(6).align_y(Center);
        e.piece(SMALL).hover(color(c.raised)).on_press(Message::Settings(to)).around(container(cells).padding([0, 8]).center_y(BAR_HEIGHT as f32 - 10.0))
    };

    let mut slots = row![].align_y(Center);
    let last = i.workspaces.occupied.last().copied().unwrap_or(0).max(i.workspaces.active).clamp(5, 10);
    for n in 1..=last {
        slots = slots.push(workspace(i, n));
    }
    for (name, in_view) in &i.workspaces.guests {
        let mark = icon(ico::SCREEN, 17.0, color(if *in_view { c.accent } else { c.muted }));
        slots = slots.push(e.piece(SMALL).hover(color(c.raised)).on_press(Message::GoTo(format!("name:{name}"))).around(container(mark).padding([0, 6]).center_y(BAR_HEIGHT as f32 - 10.0)));
    }

    let mut data = row![].spacing(2).align_y(Center);
    let m = &i.pulse.reading;
    for (drawing, tab, values) in [
        (ico::CHIP, Tab::Cpu, [number(m.cpu, "%"), number(m.cpu_temp, "°")]),
        (ico::GRAPHICS, Tab::Gpu, [number(m.gpu, "%"), number(m.gpu_temp, "°")]),
        (ico::MEMORY, Tab::Memory, [memory_short(m), None]),
        (ico::DISK, Tab::Disk, [number(ratio(m.disk_used, m.disk_total).map(|v| v * 100.0), "%"), None]),
    ] {
        // They are still one click away, in the panel of the others.
        if narrow && matches!(tab, Tab::Gpu | Tab::Disk) {
            continue;
        }
        let values: Vec<String> = values.into_iter().flatten().collect();
        // What this computer cannot measure takes no room.
        if !values.is_empty() {
            data = data.push(button(drawing, Some(values.join(" ")), Message::Look(tab)));
        }
    }
    if let Some((text, to)) = power_button(i) {
        let inner = container(e.sign(text, size, c.accent, false)).padding([0, 8]).center_y(BAR_HEIGHT as f32 - 10.0);
        data = data.push(e.piece(SMALL).hover(color(c.raised)).on_press(to).around(inner));
    }

    let left = row![button(ico::HOME, None, Message::Toggle(Panel::Launcher)), slots, data].spacing(8).align_y(Center);

    let time = format!("{} {} {}  {:02}:{:02}", weekday(weekday_index(i.now.date())).chars().take(3).collect::<String>(), i.now.day(), month(i.now.month() as usize - 1).chars().take(3).collect::<String>(), i.now.hour(), i.now.minute());
    let time = e.piece(SMALL).hover(color(c.raised)).on_press(Message::Toggle(Panel::Calendar)).around(container(e.sign(time, 16.0, c.text, true)).padding([0, 12]).center_y(BAR_HEIGHT as f32 - 10.0));

    let s = i.sound.output;
    let title = i.now_playing.as_ref().filter(|s| s.playing && !narrow).map(|s| s.title.chars().take(22).collect::<String>());
    let unread = i.notices.iter().filter(|a| a.new).count();
    let volume = if s.muted { button(ico::SPEAKER_OFF, None, Message::Toggle(Panel::Sound)) } else { button(ico::VOLUME, Some(format!("{:.0}", s.volume * 100.0)), Message::Toggle(Panel::Sound)) };
    let mut right = row![].push((!narrow).then(gap)).spacing(2).align_y(Center);
    for (n, b) in i.tray.iter().enumerate() {
        let drawing: Piece<'_> = match &b.picture {
            Picture::Raw(..) | Picture::Photo(_) => i.photos.get(&n).map_or_else(|| icon(ico::DOT, 19.0, color(c.text)), |h| image(h.clone()).width(19).height(19).into()),
            Picture::Drawing(r, tint) => {
                let tint = tint.then(|| color(c.text));
                svg(svg::Handle::from_path(r)).width(19).height(19).style(move |_, _| svg::Style { color: tint }).into()
            }
            Picture::Headphones => icon(ico::HEADPHONES, 19.0, color(c.text)),
            Picture::Missing => icon(ico::DOT, 19.0, color(c.text)),
        };
        let inner = container(drawing).padding([0, 7]).center_y(BAR_HEIGHT as f32 - 10.0);
        let p = e.piece(SMALL).hover(color(c.raised)).on_press(Message::TrayIcon(b.clone())).other(Message::TrayMenu(b.clone()));
        right = right.push(container(p.around(inner)).center_y(BAR_HEIGHT as f32));
    }
    right = right
        .push(i.game.then(|| button(ico::GAMEPAD, None, Message::Game)))
        .push(i.headset.as_ref().and_then(|h| match h {
            headset::Now::Here(s) => s.battery.map(|b| (b, s.charging)),
            headset::Now::NotAllowed => None,
        }).map(|(b, charging)| level(ico::HEADPHONES, b, charging, Section::Headset)))
        .push(i.mouse.map(|m| level(ico::MOUSE, m.percent, m.charging, Section::Mouse)))
        .push(i.recording.as_ref().map(|r| {
            let seconds = (i.time().timestamp().as_second() - r.since).max(0);
            let cells = row![icon(ico::STOP, 19.0, color(warning)), e.sign(format!("{}:{:02}", seconds / 60, seconds % 60), size, warning, true)].spacing(6).align_y(Center);
            let inner = container(cells).padding([0, 8]).center_y(BAR_HEIGHT as f32 - 10.0);
            e.piece(SMALL).hover(color(c.raised)).on_press(Message::Session(&["drg", "capture", "record"])).around(inner)
        }))
        .push(button(if i.quiet.is_on() { ico::BELL_OFF } else { ico::BELL }, (unread > 0).then(|| unread.to_string()), Message::Toggle(Panel::Notices)))
        .push(title.map(|t| button(ico::NOTE, Some(t), Message::Toggle(Panel::Sound))))
        .push(volume);
    // In use it says by whom, and there a click opens the settings: a call is not cut by accident.
    right = right.push(i.camera.as_ref().map(|cam| {
        let col = if cam.users.is_empty() { color(if cam.on { c.text } else { c.muted }).scale_alpha(if cam.on { 1.0 } else { 0.7 }) } else { color(warning) };
        let who = cam.users.first().map(|u| if cam.users.len() > 1 { format!("{} +{}", short(u), cam.users.len() - 1) } else { short(u) });
        let cells = row![icon(if cam.on || !cam.users.is_empty() { ico::CAMERA } else { ico::CAMERA_OFF }, 19.0, col)].push(who.map(|w| e.sign(w, size, warning, true))).spacing(6).align_y(Center);
        let to = if cam.users.is_empty() { Message::SwitchCamera(!cam.on) } else { Message::Settings(Section::Privacy) };
        e.piece(SMALL).hover(color(c.raised)).on_press(to).around(container(cells).padding([0, 8]).center_y(BAR_HEIGHT as f32 - 10.0))
    }));
    // Those that are off stay there, dimmed, to be turned on.
    let link = |drawing: &'static [u8], on: bool, to: Panel| -> Piece<'_> {
        let inner = container(icon(drawing, 19.0, color(if on { c.text } else { c.muted }).scale_alpha(if on { 1.0 } else { 0.7 }))).padding([0, 8]).center_y(BAR_HEIGHT as f32 - 10.0);
        container(e.piece(SMALL).hover(color(c.raised)).on_press(Message::Toggle(to)).around(inner)).center_y(BAR_HEIGHT as f32).into()
    };
    let p = &i.pulse;
    right = right
        .push(p.netbird.map(|on| link(if on { ico::NETBIRD } else { ico::NETBIRD_OFF }, on, Panel::Netbird)))
        .push(p.bluetooth.map(|on| link(ico::BLUETOOTH, on, Panel::Bluetooth)))
        .push((p.network == Network::Wired).then(|| button(ico::CABLE, None, Message::Look(Tab::Network))))
        .push(p.wifi.then(|| link(ico::WIFI, p.network == Network::Wifi, Panel::Wifi)));
    // Which power profile is in use, at a glance: only the balanced one goes unmarked.
    right = right.push(i.pulse.power.map(|power| {
        let col = if power.now == Profile::Balanced { c.text } else { c.accent };
        let inner = container(icon(power.now.drawing(), 19.0, color(col))).padding([0, 8]).center_y(BAR_HEIGHT as f32 - 10.0);
        e.piece(SMALL).hover(color(c.raised)).on_press(Message::Toggle(Panel::Battery)).around(inner)
    }));
    right = right.push(i.pulse.battery.map(|(p, plugged)| {
        let col = if p <= 15 && !plugged { warning } else { c.text };
        let cells = row![icon(if plugged { ico::BOLT } else { ico::BATTERY }, 19.0, color(col)), e.sign(format!("{p}%"), size, col, false)].spacing(6).align_y(Center);
        let inner = container(cells).padding([0, 8]).center_y(BAR_HEIGHT as f32 - 10.0);
        e.piece(SMALL).hover(color(c.raised)).on_press(Message::Toggle(Panel::Battery)).around(inner)
    }));
    let rule = container(Space::new().width(1).height(18)).style({
        let c = color(c.line);
        move |_| container::Style::default().background(c)
    });
    let right = right
        .push(container(rule).padding([0, 7]))
        .push(gear(i))
        .push(button(ico::PADLOCK, None, Message::Session(&["drg", "lock"])))
        .push(button(ico::POWER, None, Message::Toggle(Panel::Power)));

    let weather = i.weather.as_ref().map(|w| {
        let cells = row![icon(drawing(w.sky, w.day), 19.0, color(c.text)), e.sign(degrees(w.temp), 16.0, c.text, true)].spacing(6).align_y(Center);
        e.piece(SMALL).hover(color(c.raised)).on_press(Message::Toggle(Panel::Weather)).around(container(cells).padding([0, 10]).center_y(BAR_HEIGHT as f32 - 10.0))
    });
    let time = row![time].push(weather).align_y(Center);

    // With little room, the sides take what they need and the time goes between them.
    let (sides, middle) = if narrow { (Length::Shrink, Length::Fill) } else { (Length::Fill, Length::Shrink) };
    let strip = row![container(left).width(sides), container(time).width(middle).align_x(Center), container(right).width(sides)].align_y(Center).padding([0, 8]).height(Length::Fill);
    let edge = container(Space::new().width(Length::Fill).height(1)).style({
        let c = color(c.edge);
        move |_| container::Style::default().background(c)
    });
    let wallpaper = e.translucent(c.bar);
    container(column![strip, edge]).width(Length::Fill).height(Length::Fill).style(move |_| container::Style::default().background(wallpaper)).into()
}

/// The cog, with how many updates are waiting, if there are any.
fn gear(i: &Shell) -> Piece<'_> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let cog: Piece<'_> = icon(ico::GEAR, 19.0, color(c.text));
    let inner: Piece<'_> = match i.updates.pending.len() {
        0 => cog,
        // Over its corner, so that it still is a cog.
        n => stack![container(cog).padding(Padding { top: 3.0, right: match n { 0..=9 => 11.0, 10..=99 => 16.0, _ => 24.0 }, ..Padding::ZERO }), container(e.badge(n)).width(Length::Fill).align_x(End)].into(),
    };
    let inner = container(inner).padding([0, 8]).center_y(BAR_HEIGHT as f32 - 10.0);
    container(e.piece(SMALL).hover(color(c.raised)).on_press(Message::Toggle(Panel::Settings)).around(inner)).center_y(BAR_HEIGHT as f32).into()
}

fn short(name: &str) -> String {
    name.chars().take(16).collect()
}

fn workspace(i: &Shell, n: i64) -> Piece<'_> {
    use drg_core::theme::Workspaces as Drawing;
    let (e, c) = (&i.e, &i.e.theme.colors);
    let (active, occupied) = (n == i.workspaces.active, i.workspaces.occupied.contains(&n));
    let wallpaper = if active { c.accent } else if occupied { c.muted } else { c.line };
    let mark: Piece<'_> = match e.theme.bar.workspaces {
        Drawing::Numbers => {
            let number = e.sign(n.to_string(), 15.0, if active { c.ink } else if occupied { c.text } else { c.muted }, active);
            let p = e.piece(SMALL).fill(if active { color(c.accent) } else { Color::TRANSPARENT });
            p.around(container(number).center_x(24).center_y(24))
        }
        Drawing::Dots => e.piece(Shape(5.0, 0.0)).fill(color(wallpaper)).around(Space::new().width(if active { 30 } else { 10 }).height(10)),
        // The slanted mark is the shape of this theme.
        Drawing::Slanted => e.slanted(color(wallpaper), if active { 30.0 } else { 14.0 }, 10.0),
    };
    let inner = container(mark).padding([0, if e.theme.bar.workspaces == Drawing::Numbers { 0 } else { 4 }]).center_y(BAR_HEIGHT as f32);
    e.piece(Shape(0.0, 0.0)).on_press(Message::GoTo(n.to_string())).around(inner)
}


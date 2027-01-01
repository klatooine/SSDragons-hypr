//! What the computer is doing, and its battery, in detail.

use std::collections::VecDeque;

use drg_core::{
    battery::State,
    details::{Details, Disk, Program},
    i18n::{self, t, tf},
    system::{Reading, Watts},
    theme,
};
use iced::{
    Alignment::Center,
    Length,
    alignment::Horizontal,
    widget::{Space, column, container, row},
};
use shell::{
    icons::{self as ico, icon},
    look::{CONTROL, Line, color},
};

use crate::{
    Message, Piece, Shell,
    panels::{gap, list, number, ratio, watts},
};

/// Readings that are kept: five minutes, one every two seconds.
const KEPT: usize = 150;
/// Of the battery, one a minute: twelve hours.
const KEPT_BATTERY: usize = 720;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Cpu,
    Gpu,
    Memory,
    Disk,
    Network,
}

impl Tab {
    pub fn of(name: &str) -> Option<Self> {
        Some(match name {
            "system" | "cpu" => Self::Cpu,
            "gpu" => Self::Gpu,
            "memory" => Self::Memory,
            "disk" => Self::Disk,
            "network" => Self::Network,
            _ => return None,
        })
    }
}

#[derive(Default)]
pub struct Series(VecDeque<f32>);

impl Series {
    fn add(&mut self, v: Option<f32>, most: usize) {
        let Some(v) = v else { return };
        if self.0.len() >= most {
            self.0.pop_front();
        }
        self.0.push_back(v);
    }

    fn line(&self, color: theme::Color) -> Line {
        Line { values: self.0.iter().copied().collect(), color }
    }
}

/// How things have gone, for the graphs.
#[derive(Default)]
pub struct History {
    cpu: Series,
    gpu: Series,
    ram: Series,
    read: Series,
    write: Series,
    received: Series,
    sent: Series,
    battery: Series,
    pulses: usize,
}

impl History {
    pub fn add(&mut self, r: &Reading, battery: Option<u8>) {
        self.cpu.add(r.cpu, KEPT);
        self.gpu.add(r.gpu, KEPT);
        self.ram.add(ratio(r.ram_used, r.ram_total).map(|v| v * 100.0), KEPT);
        if self.pulses.is_multiple_of(30) {
            self.battery.add(battery.map(f32::from), KEPT_BATTERY);
        }
        self.pulses += 1;
    }

    /// Disks and network are only measured with the panel open.
    pub fn add_details(&mut self, d: &Details) {
        self.read.add(d.disk_read, KEPT);
        self.write.add(d.disk_write, KEPT);
        self.received.add(d.received, KEPT);
        self.sent.add(d.sent, KEPT);
    }

    pub fn closed(&mut self) {
        for s in [&mut self.read, &mut self.write, &mut self.received, &mut self.sent] {
            s.0.clear();
        }
    }
}

fn local(text: String) -> String {
    if i18n::decimal_comma() { text.replace('.', ",") } else { text }
}

/// Memory is counted in powers of two and disks in powers of ten, as their makers do.
fn gib(v: u64) -> String {
    local(format!("{:.1}", v as f64 / f64::from(1 << 30)))
}

pub fn gb(v: u64) -> String {
    local(if v < 100_000_000_000 { format!("{:.1}", v as f64 / 1e9) } else { format!("{:.0}", v as f64 / 1e9) })
}

/// `7.2/15.5 GB`, for the bar.
pub fn memory_short(r: &Reading) -> Option<String> {
    Some(format!("{}/{} GB", gib(r.ram_used?), gib(r.ram_total?)))
}

fn percent(v: f32) -> String {
    format!("{v:.0}%")
}

fn speed(v: f32) -> String {
    local(match v {
        v if v >= 1e6 => format!("{:.1} MB/s", v / 1e6),
        v => format!("{:.0} kB/s", v / 1e3),
    })
}

fn size(v: u64) -> String {
    if v >= 1 << 30 { format!("{} GB", gib(v)) } else { format!("{} MB", v >> 20) }
}

fn fact<'a>(i: &Shell, name: String, value: String) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    row![e.label(name, 15.0, c.muted, false), gap(), e.label(value, 15.0, c.text, false)].spacing(16).into()
}

/// The name of the part, its figure and the rest of what is known at a glance.
fn headline<'a>(i: &Shell, name: String, about: String, value: Option<String>, more: Option<String>) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let title = column![e.label(name, 18.0, c.text, true)].spacing(3).push((!about.is_empty()).then(|| e.label(about, 14.0, c.muted, false)));
    let mut figures = row![].spacing(14).align_y(iced::Alignment::End);
    figures = figures.push(more.map(|m| e.label(m, 18.0, c.text, false)));
    figures = figures.push(value.map(|v| e.label(v, 32.0, c.accent, true)));
    row![container(title).width(Length::Fill).clip(true), figures].spacing(16).align_y(Center).into()
}

/// The names of the lines, when there are two.
fn legend<'a>(i: &Shell, names: [(&'static str, theme::Color, Option<f32>); 2]) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    row(names.map(|(name, tint, v)| {
        let dot = container(Space::new().width(14).height(3)).style({
            let tint = color(tint);
            move |_| container::Style::default().background(tint)
        });
        row![dot, e.label(name, 15.0, c.muted, false), e.label(v.map(speed).unwrap_or_default(), 15.0, c.text, true)].spacing(8).align_y(Center).into()
    }))
    .spacing(26)
    .into()
}

fn block<'a>(i: &Shell, inner: impl Into<Piece<'a>>) -> Piece<'a> {
    i.e.piece(CONTROL).fill(color(i.e.theme.colors.raised)).around(container(inner).padding([14, 18]).width(Length::Fill))
}

fn programs<'a>(i: &Shell, title: &'static str, all: &[Program], value: impl Fn(&Program) -> String) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let rows = all.iter().map(|p| row![container(e.label(p.name.clone(), 15.0, c.text, false)).width(Length::Fill).clip(true), e.label(value(p), 15.0, c.text, false)].spacing(16).into());
    block(i, column![e.label(title, 15.0, c.muted, false), column(rows).spacing(5)].spacing(9))
}

pub fn system(i: &Shell) -> Piece<'_> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let tabs = [(Tab::Cpu, ico::CHIP, "CPU"), (Tab::Gpu, ico::GRAPHICS, "GPU"), (Tab::Memory, ico::MEMORY, "RAM"), (Tab::Disk, ico::DISK, t("Disk")), (Tab::Network, ico::WIFI, t("Network"))].map(|(tab, drawing, name)| {
        let on = i.tab == tab;
        let col = if on { c.ink } else { c.text };
        let inner = container(row![icon(drawing, 18.0, color(col)), e.label(name, 15.0, col, true)].spacing(8).align_y(Center)).center_x(Length::Fill).center_y(42);
        e.button(inner, on, Message::Tab(tab))
    });
    let none = Details::default();
    let d = i.details.as_ref().unwrap_or(&none);
    let inner = match i.tab {
        Tab::Cpu => cpu(i, d),
        Tab::Gpu => gpu(i, d),
        Tab::Memory => memory(i, d),
        Tab::Disk => disks(i, d),
        Tab::Network => network(i, d),
    };
    let minutes = std::fs::read_to_string("/proc/uptime").ok().and_then(|t| t.split('.').next()?.parse::<u64>().ok()).unwrap_or(0) / 60;
    let up = if minutes < 60 { tf("up {} min", &[&minutes]) } else { tf("up {} h", &[&(minutes / 60)]) };
    let footer = row![e.label(format!("Linux {}", d.kernel), 14.0, c.muted, false), gap(), e.label(up, 14.0, c.muted, false)];
    column![row(tabs).spacing(8), list(i, inner, 700.0), footer].spacing(18).padding(24).into()
}

fn cpu<'a>(i: &Shell, d: &Details) -> Piece<'a> {
    let (e, c, m) = (&i.e, &i.e.theme.colors, &i.pulse.reading);
    let more = [number(m.cpu_temp, "°"), m.cpu_watts.map(|w| format!("{w:.0} W"))].into_iter().flatten().collect::<Vec<_>>().join("   ");
    let mut all = column![headline(i, t("Processor").to_owned(), d.cpu.clone(), number(m.cpu, "%"), Some(more)), e.graph(vec![i.history.cpu.line(c.accent)], Some(100.0), KEPT, percent, 110.0)].spacing(16);

    let cells: Vec<Piece<'a>> = d
        .cores
        .iter()
        .enumerate()
        .map(|(n, core)| {
            let right = |s: String, w: f32| container(e.label(s, 14.0, c.muted, false)).width(w).align_x(Horizontal::Right);
            let mut cells = row![container(e.label(n.to_string(), 14.0, c.muted, false)).width(18), e.meter(core.usage.unwrap_or(0.0) / 100.0, false, 8.0), right(number(core.usage, "%").unwrap_or_default(), 38.0)].spacing(8).align_y(Center);
            cells = cells.push(core.mhz.map(|f| right(local(format!("{:.1} GHz", f as f32 / 1000.0)), 58.0)));
            cells = cells.push(core.temp.map(|t| right(format!("{t:.0}°"), 28.0)));
            cells.width(Length::Fill).into()
        })
        .collect();
    let half = cells.len().div_ceil(2);
    let mut sides = [column![].spacing(7).width(Length::Fill), column![].spacing(7).width(Length::Fill)];
    for (n, cell) in cells.into_iter().enumerate() {
        let side = usize::from(n >= half);
        sides[side] = std::mem::replace(&mut sides[side], column![]).push(cell);
    }
    let [a, b] = sides;
    all = all.push(block(i, column![e.label(t("Threads of the processor"), 15.0, c.muted, false), row![a, b].spacing(22)].spacing(10)));

    let mut facts = column![].spacing(6);
    if !d.load.is_empty() {
        let load = d.load.iter().map(|l| local(format!("{l:.2}"))).collect::<Vec<_>>().join("   ");
        facts = facts.push(fact(i, t("Load, 1, 5 and 15 min").to_owned(), load));
    }
    facts = facts.push(d.threads.map(|n| fact(i, t("Threads running").to_owned(), n.to_string())));
    facts = facts.push((!d.governor.is_empty()).then(|| fact(i, t("Power mode").to_owned(), d.governor.clone())));
    for (n, (label, rpm, max)) in d.fans.iter().enumerate() {
        let name = if label.is_empty() { tf("Fan {}", &[&(n + 1)]) } else { tf("Fan, {}", &[&label.to_lowercase()]) };
        facts = facts.push(fact(i, name, max.map_or_else(|| tf("{} rpm", &[rpm]), |m| tf("{} of {} rpm", &[rpm, &m]))));
    }
    all = all.push(block(i, facts));
    let cores = d.cores.len().max(1) as f32;
    all.push(programs(i, t("What uses it most"), &d.by_cpu, |p| local(format!("{:.1}%", p.cpu / cores)))).into()
}

fn gpu<'a>(i: &Shell, d: &Details) -> Piece<'a> {
    let (e, c, m, g) = (&i.e, &i.e.theme.colors, &i.pulse.reading, &d.gpu);
    let more = [number(m.gpu_temp, "°"), m.gpu_watts.map(|w| format!("{w:.0} W"))].into_iter().flatten().collect::<Vec<_>>().join("   ");
    let mut all = column![headline(i, t("Graphics").to_owned(), g.name.clone(), number(m.gpu, "%"), Some(more)), e.graph(vec![i.history.gpu.line(c.accent)], Some(100.0), KEPT, percent, 130.0)].spacing(16);
    if let (Some(used), Some(total)) = (g.memory_used, g.memory_total) {
        let head = row![e.label(t("Graphics memory"), 15.0, c.muted, false), gap(), e.label(tf("{} of {} GB", &[&gib(used), &gib(total)]), 15.0, c.text, false)];
        all = all.push(block(i, column![head, e.meter(used as f32 / total.max(1) as f32, false, 10.0)].spacing(9)));
    }
    let mut facts = column![].spacing(6);
    facts = facts.push(g.mhz.map(|f| fact(i, t("Clock").to_owned(), g.max_mhz.map_or_else(|| format!("{f} MHz"), |m| tf("{} of {} MHz", &[&f, &m])))));
    facts = facts.push(g.fan_percent.map(|f| fact(i, t("Fan").to_owned(), format!("{f}%"))));
    facts = facts.push(g.watts_limit.map(|w| fact(i, t("Power limit").to_owned(), format!("{w:.0} W"))));
    facts = facts.push((!g.driver.is_empty()).then(|| fact(i, t("Driver").to_owned(), g.driver.clone())));
    if m.gpu_temp.is_none() && m.cpu_temp.is_some() {
        facts = facts.push(e.label(t("It is part of the processor and shares its temperature."), 15.0, c.muted, false));
    }
    all.push(block(i, facts)).into()
}

fn memory<'a>(i: &Shell, d: &Details) -> Piece<'a> {
    let (e, c, m) = (&i.e, &i.e.theme.colors, &d.memory);
    let share = |v: u64, total: u64| v as f32 / total.max(1) as f32;
    let used = ratio(i.pulse.reading.ram_used, i.pulse.reading.ram_total).map(|v| percent(v * 100.0));
    let mut all = column![headline(i, t("Memory").to_owned(), tf("{} of {} GB", &[&gib(m.programs), &gib(m.total)]), used, None), e.graph(vec![i.history.ram.line(c.accent)], Some(100.0), KEPT, percent, 110.0)].spacing(16);
    let part = |name: &'static str, v: u64, total: u64, second: bool| -> Piece<'a> {
        let text = container(e.label(size(v), 15.0, c.text, false)).width(80).align_x(Horizontal::Right);
        row![container(e.label(name, 15.0, c.muted, false)).width(130), e.meter(share(v, total), second, 8.0), text].spacing(12).align_y(Center).into()
    };
    let parts = column![part(t("Programs"), m.programs, m.total, false), part(t("Cache"), m.cache, m.total, true), part(t("Free"), m.free, m.total, true)].spacing(8);
    all = all.push(block(i, parts));
    let swap: Piece<'a> = if m.swap_total == 0 {
        e.label(t("There is no swap."), 15.0, c.muted, false).into()
    } else {
        let head = row![e.label(if m.zram { t("Swap, in compressed memory") } else { t("Swap") }, 15.0, c.muted, false), gap(), e.label(tf("{} of {} GB", &[&gib(m.swap_used), &gib(m.swap_total)]), 15.0, c.text, false)];
        column![head, e.meter(share(m.swap_used, m.swap_total), false, 8.0)].spacing(9).into()
    };
    all.push(block(i, swap)).push(programs(i, t("What uses it most"), &d.by_memory, |p| size(p.memory))).into()
}

fn disks<'a>(i: &Shell, d: &Details) -> Piece<'a> {
    let (e, c, m) = (&i.e, &i.e.theme.colors, &i.pulse.reading);
    let share = |x: &Disk| x.used as f32 / x.total.max(1) as f32;
    let about = d.disks.first().map(|x| x.model.clone()).unwrap_or_default();
    let temp = d.disks.first().and_then(|x| x.temp).map(|t| format!("{t}°"));
    let mut all = column![headline(i, t("Disk").to_owned(), about, ratio(m.disk_used, m.disk_total).map(|v| percent(v * 100.0)), temp)].spacing(16);
    for x in &d.disks {
        let name = if x.place == "/" { t("System").to_owned() } else { x.place.clone() };
        let head = row![container(e.label(name, 15.0, c.text, true)).width(Length::Fill).clip(true), e.label(tf("{} of {} GB", &[&gb(x.used), &gb(x.total)]), 15.0, c.text, false)].spacing(12);
        let foot = tf("{} free · {}", &[&format!("{} GB", gb(x.total.saturating_sub(x.used))), &x.kind]);
        all = all.push(block(i, column![head, e.meter(share(x), false, 10.0), e.label(foot, 14.0, c.muted, false)].spacing(8)));
    }
    let names = legend(i, [(t("Reading"), c.accent, d.disk_read), (t("Writing"), c.second, d.disk_write)]);
    all.push(names).push(e.graph(vec![i.history.read.line(c.accent), i.history.write.line(c.second)], None, KEPT, speed, 110.0)).into()
}

fn network<'a>(i: &Shell, d: &Details) -> Piece<'a> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let names = legend(i, [(t("Receiving"), c.accent, d.received), (t("Sending"), c.second, d.sent)]);
    column![headline(i, t("Network").to_owned(), String::new(), None, None), names, e.graph(vec![i.history.received.line(c.accent), i.history.sent.line(c.second)], None, KEPT, speed, 150.0)].spacing(16).into()
}

/// How much the computer pushes itself, to choose.
fn profiles(i: &Shell) -> Option<Piece<'_>> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let power = i.pulse.power?;
    let buttons = power.all().map(|p| {
        let on = p == power.now;
        let col = if on { c.ink } else { c.text };
        let inner = column![icon(p.drawing(), 22.0, color(col)), e.label(p.name(), 14.0, col, true)].spacing(6).align_x(Horizontal::Center);
        e.button(container(inner).center_x(Length::Fill).center_y(68), on, Message::Power(p))
    });
    Some(column![e.label(t("Power profile"), 16.0, c.text, true), row(buttons).spacing(8)].spacing(10).into())
}

pub fn battery(i: &Shell) -> Piece<'_> {
    let (e, c) = (&i.e, &i.e.theme.colors);
    let Some(Some(b)) = &i.battery else {
        // On a desktop computer the profile matters too.
        let text = if i.battery.is_some() { t("This computer has no battery.") } else { "" };
        return column![e.label(text, 16.0, c.muted, false)].push(profiles(i)).spacing(16).padding(24).into();
    };
    let time = b.minutes.map(|m| if m < 60 { tf("{} min", &[&m]) } else { tf("{} h {} min", &[&(m / 60), &(m % 60)]) });
    let state = match (b.state, time) {
        (State::Discharging, Some(m)) => tf("{} left", &[&m]),
        (State::Charging, Some(m)) => tf("Full in {}", &[&m]),
        (State::Discharging, None) => t("In use").to_owned(),
        (State::Charging, None) => t("Charging").to_owned(),
        (State::Full, _) => t("Full").to_owned(),
        (State::Idle, _) => t("Plugged in, not charging").to_owned(),
    };
    let low = b.percent <= 15 && b.state == State::Discharging;
    let title = column![e.label(t("Battery"), 18.0, c.text, true), e.label(state, 16.0, if low { c.alert } else { c.muted }, false)].spacing(3);
    let head = row![title, gap(), e.label(format!("{}%", b.percent), 38.0, if low { c.alert } else { c.accent }, true)].align_y(Center);
    let mut all = column![head, e.meter(f32::from(b.percent) / 100.0, false, 14.0)].spacing(16);
    all = all.push(profiles(i));
    if i.history.battery.0.len() > 2 {
        all = all.push(e.graph(vec![i.history.battery.line(c.accent)], Some(100.0), i.history.battery.0.len().max(60), percent, 90.0));
    }

    let amount = |v: f32| local(format!("{v:.1} {}", b.unit));
    if let Some(health) = b.health() {
        let head = row![e.label(t("Health"), 16.0, c.text, true), gap(), e.label(percent(health * 100.0), 20.0, c.text, true)].align_y(Center);
        let mut inner = column![head, e.meter(health, true, 8.0)].spacing(8);
        if let (Some(full), Some(design)) = (b.full, b.design) {
            inner = inner.push(e.label(tf("It holds {} of the {} it held when new.", &[&amount(full), &amount(design)]), 14.0, c.muted, false));
        }
        all = all.push(block(i, inner));
    }
    let rows: Vec<(&'static str, Option<String>)> = vec![
        (if b.state == State::Charging { t("Charging at") } else { t("Drawing") }, b.watts.map(|w| local(format!("{w:.1} W")))),
        (t("Charge now"), b.now.map(amount)),
        (t("Charge cycles"), b.cycles.map(|n| n.to_string())),
        (t("Temperature"), b.temp.map(|t| local(format!("{t:.1} °C")))),
        (t("Voltage"), b.volts.map(|v| local(format!("{v:.2} V")))),
        (t("Current"), b.amps.map(|a| local(format!("{a:.2} A")))),
        (t("Stops charging at"), b.limit.map(|l| format!("{l}%"))),
        (t("Technology"), Some(b.technology.clone())),
        (t("Maker"), Some(b.maker.clone())),
        (t("Model"), Some(b.model.clone())),
        (t("Serial number"), Some(b.serial.clone())),
    ];
    let facts = rows.into_iter().filter_map(|(n, v)| Some((n, v.filter(|v| !v.is_empty())?))).map(|(n, v)| fact(i, n.to_owned(), v));
    all = all.push(block(i, column(facts).spacing(7)));
    all.padding(24).into()
}

/// What the whole computer draws, for whoever has no battery to look at.
pub fn power_button(i: &Shell) -> Option<(String, Message)> {
    let to = if matches!(i.pulse.reading.watts, Some(Watts::Real(_))) || i.pulse.battery.is_some() { Message::Toggle(crate::Panel::Battery) } else { Message::Look(Tab::Cpu) };
    Some((watts(i)?, to))
}

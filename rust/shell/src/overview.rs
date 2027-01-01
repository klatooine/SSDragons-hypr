//! What there is in each workspace, and a small picture of every window.

use std::{collections::HashMap, process::{Command, Stdio}};

use iced::{futures::Stream, widget::image::Handle};
use serde::Deserialize;

use crate::feeds::{ask, hyprland, is_fixed, spread};

/// As wide as they get on the screen, more or less.
const WIDTH: u32 = 960;

#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    /// The name by which its picture is asked for.
    pub id: String,
    pub class: String,
    /// Within its monitor, from 0 to 1.
    pub at: (f32, f32),
    pub size: (f32, f32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Workspace {
    /// `3`, or `name:fixed-DP-1`.
    pub target: String,
    /// `None`: that of a fixed monitor.
    pub number: Option<i64>,
    /// In view on the monitor in use.
    pub active: bool,
    /// Width by height of its monitor.
    pub shape: f32,
    /// From the bottom up.
    pub windows: Vec<Window>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Overview {
    /// The size of the monitor in use.
    pub screen: (f32, f32),
    pub workspaces: Vec<Workspace>,
    /// The first number without windows, to start afresh.
    pub free: Option<i64>,
}

/// A window to jump to with Alt + Tab.
#[derive(Debug, Clone, PartialEq)]
pub struct Open {
    pub id: String,
    pub class: String,
    pub title: String,
    /// The number of its workspace, if it has one.
    pub workspace: Option<i64>,
}

#[derive(Deserialize)]
struct Place {
    id: Option<i64>,
    #[serde(default)]
    name: String,
    /// In the list of workspaces, the name of the monitor.
    #[serde(default)]
    monitor: String,
}

#[derive(Deserialize)]
struct Monitor {
    name: String,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    scale: f32,
    #[serde(default)]
    transform: u8,
    focused: bool,
    #[serde(rename = "activeWorkspace")]
    workspace: Place,
}

impl Monitor {
    fn size(&self) -> (f32, f32) {
        let (w, h) = (self.width / self.scale.max(0.1), self.height / self.scale.max(0.1));
        // Turned on its side.
        if self.transform % 2 == 1 { (h, w) } else { (w, h) }
    }
}

#[derive(Deserialize)]
struct Client {
    #[serde(rename = "stableId")]
    id: String,
    class: String,
    #[serde(default)]
    title: String,
    mapped: bool,
    #[serde(default)]
    hidden: bool,
    at: (f32, f32),
    size: (f32, f32),
    workspace: Place,
    floating: bool,
    fullscreen: u8,
    /// 0 is the one in use.
    #[serde(rename = "focusHistoryID")]
    recent: i64,
}

pub fn look() -> Option<Overview> {
    let dir = hyprland()?;
    sort_out(&ask(&dir, "j/monitors")?, &ask(&dir, "j/workspaces")?, &ask(&dir, "j/clients")?)
}

fn sort_out(monitors: &str, places: &str, clients: &str) -> Option<Overview> {
    let monitors: Vec<Monitor> = serde_json::from_str(monitors).ok()?;
    let mut places: Vec<Place> = serde_json::from_str(places).ok()?;
    let mut clients: Vec<Client> = serde_json::from_str(clients).ok()?;
    let here = monitors.iter().find(|m| m.focused).or(monitors.first())?;
    // Those with a number first, in order; the hidden ones have none.
    places.retain(|p| p.id.is_some_and(|id| id > 0) || is_fixed(&p.name));
    places.sort_by_key(|p| (p.id.is_none(), p.id, p.name.clone()));
    clients.retain(|c| c.mapped && !c.hidden);
    clients.sort_by_key(|c| (c.fullscreen > 0, c.floating, -c.recent));
    let mut workspaces: Vec<Workspace> = Vec::new();
    for p in &places {
        let m = monitors.iter().find(|m| m.name == p.monitor).unwrap_or(here);
        let (w, h) = m.size();
        let windows: Vec<Window> = clients
            .iter()
            .filter(|c| c.workspace.name == p.name)
            .map(|c| Window { id: c.id.clone(), class: c.class.clone(), at: ((c.at.0 - m.x) / w, (c.at.1 - m.y) / h), size: (c.size.0 / w, c.size.1 / h) })
            .collect();
        let active = here.workspace.name == p.name;
        if windows.is_empty() && !active {
            continue;
        }
        let number = p.id.filter(|id| *id > 0);
        workspaces.push(Workspace { target: number.map_or_else(|| format!("name:{}", p.name), |n| n.to_string()), number, active, shape: w / h, windows });
    }
    let free = (1..=10).find(|n| !workspaces.iter().any(|w| w.number == Some(*n)));
    Some(Overview { screen: here.size(), workspaces, free })
}

/// The size of the monitor in use, and all the windows.
pub fn open() -> Option<((f32, f32), Vec<Open>)> {
    let dir = hyprland()?;
    let monitors: Vec<Monitor> = serde_json::from_str(&ask(&dir, "j/monitors")?).ok()?;
    let clients: Vec<Client> = serde_json::from_str(&ask(&dir, "j/clients")?).ok()?;
    let screen = monitors.iter().find(|m| m.focused).or(monitors.first())?.size();
    let all = clients.into_iter().map(|c| Open { id: c.id, class: c.class, title: c.title, workspace: c.workspace.id.filter(|id| *id > 0) });
    Some((screen, all.collect()))
}

/// Each one as soon as it is ready. They stay in memory and go nowhere else.
pub fn pictures(ids: Vec<String>) -> impl Stream<Item = (String, Handle)> {
    spread(ids, |id| picture(&id).map(|h| (id, h)))
}

fn picture(id: &str) -> Option<Handle> {
    // It comes from Hyprland, but it ends up in a command.
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    // Making it small here is much faster than asking grim to.
    let r = Command::new("grim").args(["-s", "1", "-t", "ppm", "-T", id, "-"]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    let whole = image::load_from_memory_with_format(&r.stdout, image::ImageFormat::Pnm).ok()?;
    let small = if whole.width() > WIDTH { whole.thumbnail(WIDTH, u32::MAX) } else { whole }.into_rgba8();
    Some(Handle::from_rgba(small.width(), small.height(), small.into_raw()))
}

/// How many go side by side, and how wide each one is, for all of them to fit in `room`.
pub fn grid(count: usize, shape: f32, room: (f32, f32), gap: f32, label: f32) -> (usize, f32) {
    let count = count.max(1);
    (1..=count)
        .map(|columns| {
            let rows = count.div_ceil(columns) as f32;
            let wide = (room.0 - gap * (columns - 1) as f32) / columns as f32;
            let tall = (room.1 - gap * (rows - 1.0)) / rows - label;
            (columns, wide.min(tall * shape).min(room.0 * 0.45).max(40.0))
        })
        .fold((1, 0.0), |best, now| if now.1 > best.1 + 0.5 { now } else { best })
}

/// Forgets the pictures of the windows that are gone.
pub fn tidy(pictures: &mut HashMap<String, Handle>, o: &Overview) {
    pictures.retain(|id, _| o.workspaces.iter().flat_map(|w| &w.windows).any(|w| w.id == *id));
}

/// The same as `grid` for Alt + Tab: in as few lines as they can be while they are still
/// easy to tell apart, and no bigger than needed.
pub fn strip(count: usize, shape: f32, room: (f32, f32), gap: f32, label: f32) -> (usize, f32) {
    const SMALL: f32 = 200.0;
    const BIG: f32 = 300.0;
    let count = count.max(1);
    (1..=count)
        .map(|lines| (lines, count.div_ceil(lines)))
        .map(|(lines, columns)| (lines as f32, columns, ((room.0 - gap * (columns - 1) as f32) / columns as f32).min(BIG)))
        .find(|(lines, _, wide)| *wide >= SMALL && (wide / shape + label) * lines + gap * (lines - 1.0) <= room.1)
        .map_or_else(|| grid(count, shape, room, gap, label), |(_, columns, wide)| (columns, wide))
}

#[cfg(test)]
mod tests {
    use super::{grid, sort_out, strip};

    #[test]
    fn what_there_is() {
        let monitors = r#"[{"name":"A","x":0,"y":0,"width":2000,"height":1000,"scale":2,"transform":0,"focused":true,"activeWorkspace":{"id":2,"name":"2"}},
            {"name":"B","x":1000,"y":0,"width":1000,"height":500,"scale":1,"transform":1,"focused":false,"activeWorkspace":{"name":"fixed-B"}}]"#;
        let places = r#"[{"name":"special:mail","monitor":"A"},{"name":"fixed-B","monitor":"B"},{"id":2,"name":"2","monitor":"A"},{"id":1,"name":"1","monitor":"A"},{"id":5,"name":"5","monitor":"A"}]"#;
        let client = |id: &str, at: &str, floating: bool, recent: u8, place: &str| format!(r#"{{"stableId":"{id}","class":"x","mapped":true,"hidden":false,"at":{at},"size":[250,500],"workspace":{{"name":"{place}"}},"floating":{floating},"fullscreen":0,"focusHistoryID":{recent}}}"#);
        let clients = format!("[{},{},{},{},{}]", client("a", "[0,0]", true, 3, "1"), client("b", "[500,0]", false, 0, "1"), client("c", "[0,0]", false, 2, "1"), client("d", "[1000,0]", false, 1, "fixed-B"), client("e", "[0,0]", false, 4, "special:mail"));
        let o = sort_out(monitors, places, &clients).unwrap();
        assert_eq!((o.screen, o.free), ((1000.0, 500.0), Some(3)));
        // The empty one in view stays; the empty one out of sight and the hidden one do not.
        assert_eq!(o.workspaces.iter().map(|w| (w.target.as_str(), w.active, w.shape)).collect::<Vec<_>>(), [("1", false, 2.0), ("2", true, 2.0), ("name:fixed-B", false, 0.5)]);
        // The floating one on top, and then the most recent.
        assert_eq!(o.workspaces[0].windows.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["c", "b", "a"]);
        assert_eq!((o.workspaces[0].windows[1].at, o.workspaces[0].windows[1].size), ((0.5, 0.0), (0.25, 1.0)));
        assert_eq!((o.workspaces[2].windows[0].at, o.workspaces[2].windows[0].size), ((0.0, 0.0), (0.5, 0.5)));
    }

    #[test]
    fn as_few_lines_as_possible() {
        let strip = |count| strip(count, 1.6, (1300.0, 700.0), 16.0, 40.0);
        assert_eq!((strip(1), strip(4), strip(5).0, strip(6).0, strip(7).0), ((1, 300.0), (4, 300.0), 5, 6, 4));
        for count in 1..=90 {
            let (columns, wide) = strip(count);
            let lines = count.div_ceil(columns) as f32;
            assert!(wide * columns as f32 + 16.0 * (columns - 1) as f32 <= 1300.5, "{count}");
            assert!(wide <= 40.0 || (wide / 1.6 + 40.0) * lines + 16.0 * (lines - 1.0) <= 700.5, "{count}");
        }
    }

    #[test]
    fn they_all_fit() {
        for count in 1..=12 {
            let (columns, wide) = grid(count, 1.6, (1600.0, 900.0), 20.0, 30.0);
            let rows = count.div_ceil(columns) as f32;
            assert!(wide * columns as f32 + 20.0 * (columns - 1) as f32 <= 1600.5);
            assert!((wide / 1.6 + 30.0) * rows + 20.0 * (rows - 1.0) <= 900.5, "{count}");
        }
        assert_eq!((grid(2, 1.6, (1600.0, 900.0), 20.0, 30.0).0, grid(5, 1.6, (1600.0, 900.0), 20.0, 30.0).0), (2, 3));
    }
}

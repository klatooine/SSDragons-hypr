//! The tray: the icons programs leave in the bar and their menus
//! (StatusNotifierItem and com.canonical.dbusmenu).

use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
    time::Duration,
};

use iced::futures::{SinkExt, Stream, StreamExt, channel::mpsc, stream};
use zbus::{
    Connection, MatchRule, MessageStream, Proxy, connection, fdo, interface,
    message::{Header, Type},
    object_server::SignalEmitter,
    proxy::{self, CacheProperties},
    zvariant::{OwnedValue, Structure, Value},
};

use crate::bus;

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const LIMIT: usize = 24;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picture {
    Raw(u32, u32, Vec<u8>),
    /// `true`: it is a single color and is tinted like the rest of the bar.
    Drawing(PathBuf, bool),
    Photo(PathBuf),
    Headphones,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayIcon {
    who: String,
    path: String,
    menu: Option<String>,
    menu_only: bool,
    pub title: String,
    pub picture: Picture,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub id: i32,
    pub text: String,
    pub active: bool,
    pub checked: bool,
    pub rule: bool,
    pub level: u8,
}

#[derive(Debug, Clone)]
pub enum Update {
    Ready(mpsc::Sender<Request>),
    Icons(Vec<TrayIcon>),
    Menu(TrayIcon, Vec<MenuItem>),
}

#[derive(Debug, Clone)]
pub enum Request {
    Open(TrayIcon),
    Menu(TrayIcon),
    Choose(TrayIcon, i32),
}

struct Watcher {
    tx: mpsc::Sender<(String, String)>,
    list: Vec<String>,
}

#[interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    async fn register_status_notifier_item(&mut self, service: String, #[zbus(header)] h: Header<'_>, #[zbus(signal_emitter)] e: SignalEmitter<'_>) -> fdo::Result<()> {
        let sender = h.sender().map(ToString::to_string).unwrap_or_default();
        let (who, path) = if service.starts_with('/') { (sender, service) } else { (service, "/StatusNotifierItem".to_owned()) };
        self.list.retain(|l| !l.starts_with(&format!("{who}/")));
        self.list.truncate(LIMIT);
        self.list.push(format!("{who}{path}"));
        let _ = Self::status_notifier_item_registered(&e, &format!("{who}{path}")).await;
        let _ = self.tx.send((who, path)).await;
        Ok(())
    }

    fn register_status_notifier_host(&self, _servicio: &str) {}

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.list.clone()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    async fn status_notifier_item_registered(e: &SignalEmitter<'_>, which: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_unregistered(e: &SignalEmitter<'_>, which: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(e: &SignalEmitter<'_>) -> zbus::Result<()>;
}

enum Step {
    New(String, String),
    Changed(String),
    Gone(String),
    Asked(Request),
}

fn find_drawing(name: &str, dir: &str) -> Picture {
    let of = |r: PathBuf| {
        let tint = r.file_stem().is_some_and(|n| n.to_string_lossy().ends_with("-symbolic"));
        if r.extension().is_some_and(|e| e == "svg") { Picture::Drawing(r, tint) } else { Picture::Photo(r) }
    };
    let valid = |r: &Path| fs::metadata(r).is_ok_and(|m| m.is_file() && m.len() < 2 << 20);
    if name.starts_with('/') {
        let r = PathBuf::from(name);
        return if valid(&r) { of(r) } else { Picture::Missing };
    }
    if name.is_empty() || name.len() > 120 || name.contains('/') {
        return Picture::Missing;
    }
    let mut bases = Vec::new();
    if dir.starts_with('/') {
        bases.push(PathBuf::from(dir));
        bases.push(Path::new(dir).join("hicolor"));
    }
    if let Some(home) = env::var_os("HOME") {
        bases.push(Path::new(&home).join(".local/share/icons/hicolor"));
    }
    bases.extend(["hicolor", "Adwaita", "breeze-dark", "breeze"].map(|t| Path::new("/usr/share/icons").join(t)));
    for n in [name.to_owned(), format!("{name}-symbolic")] {
        for b in &bases {
            for place in ["", "scalable/apps", "symbolic/devices", "symbolic/apps", "symbolic/status", "scalable/status", "64x64/apps", "48x48/apps", "32x32/apps", "24x24/apps", "24x24/panel", "22x22/apps", "status/24", "devices/22", "status/22"] {
                for ext in ["svg", "png"] {
                    let r = b.join(place).join(format!("{n}.{ext}"));
                    if valid(&r) {
                        return of(r);
                    }
                }
            }
        }
    }
    let r = Path::new("/usr/share/pixmaps").join(format!("{name}.png"));
    if valid(&r) {
        return Picture::Photo(r);
    }
    if name.contains("headset") || name.contains("headphone") { Picture::Headphones } else { Picture::Missing }
}

async fn parse(c: &Connection, who: &str, path: &str) -> zbus::Result<TrayIcon> {
    // Without the cache: filling it waits for ever for one that does not answer.
    let p: Proxy<'_> = proxy::Builder::new(c).destination(who.to_owned())?.path(path.to_owned())?.interface(ITEM)?.cache_properties(CacheProperties::No).build().await?;
    let id = p.get_property::<String>("Id").await?;
    let title = p.get_property::<String>("Title").await.unwrap_or_default();
    let mut name = p.get_property::<String>("IconName").await.unwrap_or_default();
    let dir = p.get_property::<String>("IconThemePath").await.unwrap_or_default();
    let mut dots = p.get_property::<Vec<(i32, i32, Vec<u8>)>>("IconPixmap").await.unwrap_or_default();
    if p.get_property::<String>("Status").await.is_ok_and(|s| s == "NeedsAttention")
        && let Ok(n) = p.get_property::<String>("AttentionIconName").await && !n.is_empty()
    {
        name = n;
    }
    let mut picture = find_drawing(&name, &dir);
    if picture == Picture::Missing {
        // The smallest one that does not have to be stretched.
        dots.sort_by_key(|(w, _, _)| *w);
        let n = dots.iter().position(|(w, _, _)| *w >= 22).unwrap_or(dots.len().saturating_sub(1));
        if let Some((w, h, d)) = dots.into_iter().nth(n)
            && let (Ok(w), Ok(h)) = (u32::try_from(w), u32::try_from(h))
            && (1..=512).contains(&w)
            && (1..=512).contains(&h)
            && d.len() == w as usize * h as usize * 4
        {
            let rgba = d.as_chunks::<4>().0.iter().flat_map(|p| [p[1], p[2], p[3], p[0]]).collect();
            picture = Picture::Raw(w, h, rgba);
        }
    }
    let menu = p.get_property::<zbus::zvariant::OwnedObjectPath>("Menu").await.ok().map(|m| m.to_string()).filter(|m| m != "/" && m != "/NO_DBUSMENU");
    Ok(TrayIcon {
        who: who.to_owned(),
        path: path.to_owned(),
        menu,
        menu_only: p.get_property::<bool>("ItemIsMenu").await.unwrap_or(false),
        title: if title.is_empty() { id } else { title },
        picture,
    })
}

type Branch = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);

fn flatten_item(props: &HashMap<String, OwnedValue>, id: i32, level: u8, out: &mut Vec<MenuItem>) -> bool {
    let text = |k: &str| props.get(k).and_then(|v| v.downcast_ref::<String>().ok()).unwrap_or_default();
    let si = |k: &str| props.get(k).and_then(|v| v.downcast_ref::<bool>().ok()).unwrap_or(true);
    if !si("visible") || out.len() > 80 {
        return false;
    }
    if id != 0 {
        // A "_" marks the shortcut key; two are a real one.
        let t = text("label").replace("__", "\u{1}").replace('_', "").replace('\u{1}', "_");
        let checked = props.get("toggle-state").and_then(|v| v.downcast_ref::<i32>().ok()) == Some(1);
        out.push(MenuItem { id, text: t.chars().take(80).collect(), active: si("enabled"), checked, rule: text("type") == "separator", level });
    }
    true
}

fn walk(branches: &[OwnedValue], level: u8, out: &mut Vec<MenuItem>) {
    if level > 3 {
        return;
    }
    for r in branches {
        let Ok(s) = r.downcast_ref::<Structure<'_>>() else { continue };
        let Ok((id, props, children)) = Branch::try_from(s) else { continue };
        if flatten_item(&props, id, level, out) {
            walk(&children, level + 1, out);
        }
    }
}

async fn menu(c: &Connection, i: &TrayIcon) -> zbus::Result<Vec<MenuItem>> {
    let Some(path) = &i.menu else { return Ok(Vec::new()) };
    let p = Proxy::new(c, i.who.clone(), path.clone(), "com.canonical.dbusmenu").await?;
    let _ = p.call_method("AboutToShow", &(0i32)).await;
    let (_, (_, _, children)): (u32, Branch) = p.call("GetLayout", &(0i32, -1i32, Vec::<&str>::new())).await?;
    let mut out = Vec::new();
    walk(&children, 0, &mut out);
    Ok(out)
}

async fn serve(mut tx: mpsc::Sender<Update>) -> zbus::Result<()> {
    let (new_tx, arrivals) = mpsc::channel(64);
    let (emit, requests) = mpsc::channel(16);
    // Three connections, because a full queue of signals stops all of its own: while an icon
    // does not answer, the others still sign up and are still heard. Thunderbird waits a second
    // to sign up and then gives up for good.
    let desk = connection::Builder::session()?.serve_at("/StatusNotifierWatcher", Watcher { tx: new_tx, list: Vec::new() })?.build().await?;
    let ears = Connection::session().await?;
    let c = connection::Builder::session()?.method_timeout(Duration::from_secs(3)).build().await?;
    let watcher = desk.object_server().interface::<_, Watcher>("/StatusNotifierWatcher").await?;
    let rule = MatchRule::builder().msg_type(Type::Signal).interface(ITEM)?.build();
    let changes = MessageStream::for_match_rule(rule, &ears, Some(64)).await?;
    let deaths = fdo::DBusProxy::new(&ears).await?.receive_name_owner_changed().await?;
    // The last thing: whoever is waiting for a tray signs up as soon as the name appears.
    bus::own(&desk, WATCHER).await?;
    let _ = Watcher::status_notifier_host_registered(watcher.signal_emitter()).await;
    let _ = tx.send(Update::Ready(emit)).await;

    let mut steps = stream::select_all([
        arrivals.map(|(q, r)| Some(Step::New(q, r))).boxed(),
        changes.map(|m| Some(Step::Changed(m.ok()?.header().sender()?.to_string()))).boxed(),
        deaths
            .map(|m| {
                let a = m.args().ok()?;
                a.new_owner().is_none().then(|| Step::Gone(a.name().to_string()))
            })
            .boxed(),
        requests.map(|p| Some(Step::Asked(p))).boxed(),
    ]);
    let mut icons: Vec<TrayIcon> = Vec::new();
    while let Some(step) = steps.next().await {
        let before = icons.clone();
        match step {
            Some(Step::New(who, path)) if icons.len() < LIMIT => match parse(&c, &who, &path).await {
                Ok(i) => {
                    icons.retain(|o| o.who != i.who);
                    icons.push(i);
                }
                Err(e) => eprintln!("A tray icon does not answer: {e}"),
            },
            Some(Step::Changed(sender)) => {
                // It signs with its short name; the icon may be listed under the long one.
                for i in &mut icons {
                    let own = i.who == sender || fdo::DBusProxy::new(&c).await?.get_name_owner(i.who.as_str().try_into()?).await.is_ok_and(|d| d.as_str() == sender);
                    if own && let Ok(n) = parse(&c, &i.who, &i.path).await {
                        *i = n;
                    }
                }
            }
            Some(Step::Gone(who)) => {
                icons.retain(|i| i.who != who);
                watcher.get_mut().await.list.retain(|l| !l.starts_with(&format!("{who}/")));
            }
            Some(Step::Asked(p)) => {
                let (i, chosen) = match p {
                    Request::Open(i) => {
                        let q = Proxy::new(&c, i.who.clone(), i.path.clone(), ITEM).await?;
                        if !i.menu_only && q.call_method("Activate", &(0i32, 0i32)).await.is_ok() {
                            continue;
                        }
                        (i, None)
                    }
                    Request::Menu(i) => (i, None),
                    Request::Choose(i, n) => (i, Some(n)),
                };
                if let (Some(n), Some(path)) = (chosen, &i.menu) {
                    let q = Proxy::new(&c, i.who.clone(), path.clone(), "com.canonical.dbusmenu").await?;
                    let _ = q.call_method("Event", &(n, "clicked", Value::from(0i32), 0u32)).await;
                    continue;
                }
                match menu(&c, &i).await {
                    Ok(m) if !m.is_empty() => drop(tx.send(Update::Menu(i, m)).await),
                    Ok(_) => {}
                    Err(e) => eprintln!("\"{}\" does not show its menu: {e}", i.title),
                }
                continue;
            }
            _ => {}
        }
        if icons != before {
            let _ = tx.send(Update::Icons(icons.clone())).await;
        }
    }
    Ok(())
}

pub fn watch() -> impl Stream<Item = Update> {
    iced::stream::channel(32, async |tx| {
        if let Err(e) = serve(tx).await {
            eprintln!("There is no tray: {e}");
        }
    })
}

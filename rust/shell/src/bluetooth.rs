//! Bluetooth, through BlueZ: turning it on, pairing, connecting and forgetting.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::Duration,
};

use drg_core::apply::run_quiet;
use iced::futures::{SinkExt, Stream, channel::{mpsc, oneshot}};
use zbus::{
    blocking::{Connection, Proxy},
    fdo, interface,
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue},
};

const BLUEZ: &str = "org.bluez";
const AGENT: &str = "/drg/bluetooth";

/// The device that was chosen here to pair, while it does.
static PAIRING: Mutex<Option<String>> = Mutex::new(None);

struct Pairing;

impl Pairing {
    fn with(device: &str) -> Self {
        *PAIRING.lock().unwrap_or_else(PoisonError::into_inner) = Some(device.to_owned());
        Self
    }

    fn is(device: &ObjectPath<'_>) -> bool {
        PAIRING.lock().unwrap_or_else(PoisonError::into_inner).as_deref() == Some(device.as_str())
    }
}

impl Drop for Pairing {
    fn drop(&mut self) {
        *PAIRING.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bluetooth {
    /// There is an adapter.
    pub there: bool,
    pub on: bool,
    pub devices: Vec<Device>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    pub battery: Option<u8>,
    /// As BlueZ calls it: `audio-headset`, `input-mouse`...
    pub kind: String,
    strength: i16,
    path: OwnedObjectPath,
}

impl Device {
    pub fn id(&self) -> &str {
        self.path.as_str()
    }
}

/// What a device needs to be told, or shown, to pair.
#[derive(Debug, Clone)]
pub struct Question {
    pub device: String,
    pub code: Option<String>,
    /// `None`: the code is only to be typed on the device.
    answer: Option<Arc<Mutex<Option<oneshot::Sender<bool>>>>>,
}

impl Question {
    pub fn wants_answer(&self) -> bool {
        self.answer.is_some()
    }

    pub fn answer(&self, yes: bool) {
        if let Some(tx) = self.answer.as_ref().and_then(|a| a.lock().ok()?.take()) {
            let _ = tx.send(yes);
        }
    }
}

#[derive(Debug, Clone)]
pub enum Update {
    Now(Bluetooth),
    /// `None`: it is no longer waiting.
    Asks(Option<Question>),
}

type Objects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

fn proxy<'a>(c: &Connection, path: impl TryInto<ObjectPath<'a>, Error: Into<zbus::Error>>, interface: &'a str) -> zbus::Result<Proxy<'a>> {
    zbus::blocking::proxy::Builder::new(c).destination(BLUEZ)?.path(path)?.interface(interface)?.cache_properties(zbus::proxy::CacheProperties::No).build()
}

fn objects(c: &Connection) -> zbus::Result<Objects> {
    proxy(c, "/", "org.freedesktop.DBus.ObjectManager")?.call("GetManagedObjects", &())
}

fn adapter(all: &Objects) -> Option<(&OwnedObjectPath, bool)> {
    let mut found: Vec<_> = all.iter().filter_map(|(path, i)| Some((path, get(i.get("org.bluez.Adapter1")?, "Powered").unwrap_or(false)))).collect();
    found.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
    found.first().copied()
}

fn get<T: TryFrom<OwnedValue>>(p: &HashMap<String, OwnedValue>, name: &str) -> Option<T> {
    T::try_from(p.get(name)?.try_clone().ok()?).ok()
}

fn list(all: &Objects) -> Bluetooth {
    let Some((_, on)) = adapter(all) else { return Bluetooth::default() };
    let mut devices: Vec<Device> = all
        .iter()
        .filter_map(|(path, i)| {
            let d = i.get("org.bluez.Device1")?;
            let paired = get(d, "Paired").unwrap_or(false);
            // Without a name there is no telling what it is; there are always many.
            let name = get::<String>(d, "Name").or_else(|| paired.then(|| get(d, "Alias")).flatten())?;
            Some(Device {
                name,
                paired,
                connected: get(d, "Connected").unwrap_or(false),
                battery: i.get("org.bluez.Battery1").and_then(|b| get(b, "Percentage")),
                kind: get(d, "Icon").unwrap_or_default(),
                strength: get(d, "RSSI").unwrap_or(i16::MIN),
                path: path.clone(),
            })
        })
        .collect();
    devices.sort_by(|a, b| (b.connected, b.paired, b.strength / 10, &a.name).cmp(&(a.connected, a.paired, a.strength / 10, &b.name)));
    Bluetooth { there: true, on, devices }
}

/// For the bar: whether it is on, if there is one.
pub fn is_on(c: &Connection) -> Option<bool> {
    Some(adapter(&objects(c).ok()?)?.1)
}

struct Agent {
    tx: mpsc::Sender<Update>,
}

impl Agent {
    async fn show(&mut self, device: &ObjectPath<'_>, code: Option<String>, answer: Option<oneshot::Sender<bool>>) {
        let answer = answer.map(|a| Arc::new(Mutex::new(Some(a))));
        let _ = self.tx.send(Update::Asks(Some(Question { device: device.as_str().to_owned(), code, answer }))).await;
    }

    async fn ask(&mut self, device: &ObjectPath<'_>, code: Option<String>) -> fdo::Result<()> {
        let (tx, rx) = oneshot::channel();
        self.show(device, code, Some(tx)).await;
        let yes = rx.await.unwrap_or(false);
        let _ = self.tx.send(Update::Asks(None)).await;
        if yes { Ok(()) } else { Err(fdo::Error::AccessDenied("rejected".into())) }
    }
}

#[interface(name = "org.bluez.Agent1")]
impl Agent {
    async fn request_confirmation(&mut self, device: ObjectPath<'_>, passkey: u32) -> fdo::Result<()> {
        self.ask(&device, Some(format!("{passkey:06}"))).await
    }

    async fn request_authorization(&mut self, device: ObjectPath<'_>) -> fdo::Result<()> {
        self.ask(&device, None).await
    }

    async fn display_passkey(&mut self, device: ObjectPath<'_>, passkey: u32, _entered: u16) {
        self.show(&device, Some(format!("{passkey:06}")), None).await;
    }

    async fn display_pin_code(&mut self, device: ObjectPath<'_>, pincode: String) {
        self.show(&device, Some(pincode), None).await;
    }

    /// Old headsets and mice, all with the same one. Only for the one chosen here: anyone
    /// nearby can ask, and it could be a keyboard that types by itself.
    async fn request_pin_code(&self, device: ObjectPath<'_>) -> fdo::Result<String> {
        if Pairing::is(&device) { Ok("0000".into()) } else { Err(fdo::Error::AccessDenied("nobody chose it".into())) }
    }

    async fn request_passkey(&self, _device: ObjectPath<'_>) -> fdo::Result<u32> {
        Err(fdo::Error::NotSupported("no keypad".into()))
    }

    /// BlueZ does not ask for those that are trusted, which are all the ones paired here.
    async fn authorize_service(&mut self, device: ObjectPath<'_>, _uuid: String) -> fdo::Result<()> {
        if Pairing::is(&device) { Ok(()) } else { self.ask(&device, None).await }
    }

    async fn cancel(&mut self) {
        let _ = self.tx.send(Update::Asks(None)).await;
    }

    async fn release(&self) {}
}

/// The devices around, and what they ask, while the panel is open.
pub fn watch() -> impl Stream<Item = Update> {
    iced::stream::channel(32, async move |mut tx: mpsc::Sender<Update>| {
        let _ = thread::Builder::new().name("bluetooth".into()).spawn(move || {
            let Ok(c) = Connection::system() else { return };
            let _ = c.object_server().at(AGENT, Agent { tx: tx.clone() });
            let (mut agent, mut searching) = (false, false);
            let path = ObjectPath::from_static_str_unchecked(AGENT);
            // When this connection ends, BlueZ drops the agent and stops searching.
            loop {
                let all = objects(&c).unwrap_or_default();
                let now = adapter(&all);
                if !agent && !all.is_empty() && let Ok(m) = proxy(&c, "/org/bluez", "org.bluez.AgentManager1") {
                    agent = m.call_method("RegisterAgent", &(&path, "KeyboardDisplay")).is_ok();
                    let _ = m.call_method("RequestDefaultAgent", &(&path,));
                }
                let on = now.is_some_and(|(_, on)| on);
                if let Some((a, true)) = now && !searching && let Ok(p) = proxy(&c, a.as_ref(), "org.bluez.Adapter1") {
                    searching = p.call_method("StartDiscovery", &()).is_ok();
                }
                searching &= on;
                if iced::futures::executor::block_on(tx.send(Update::Now(list(&all)))).is_err() {
                    return;
                }
                thread::sleep(Duration::from_millis(1500));
            }
        });
    })
}

pub fn turn(on: bool) -> zbus::Result<()> {
    if on {
        run_quiet("rfkill", &["unblock", "bluetooth"]);
    }
    let c = Connection::system()?;
    if let Some((a, _)) = adapter(&objects(&c)?) {
        proxy(&c, a.as_ref(), "org.bluez.Adapter1")?.set_property("Powered", on)?;
    }
    Ok(())
}

/// Pairs it first if it is new. Waits until it is connected.
pub fn connect(d: &Device) -> zbus::Result<()> {
    let c = Connection::system()?;
    let p = proxy(&c, d.path.as_ref(), "org.bluez.Device1")?;
    let _pairing = Pairing::with(d.id());
    if !d.paired {
        p.call_method("Pair", &())?;
        // So that it can come back on its own.
        p.set_property("Trusted", true)?;
    }
    p.call_method("Connect", &()).map(drop)
}

pub fn disconnect(d: &Device) -> zbus::Result<()> {
    let c = Connection::system()?;
    proxy(&c, d.path.as_ref(), "org.bluez.Device1")?.call_method("Disconnect", &()).map(drop)
}

pub fn forget(d: &Device) -> zbus::Result<()> {
    let c = Connection::system()?;
    let all = objects(&c)?;
    if let Some((a, _)) = adapter(&all) {
        proxy(&c, a.as_ref(), "org.bluez.Adapter1")?.call_method("RemoveDevice", &(&d.path,))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_chosen_one_gets_the_pin() {
        let agent = Agent { tx: mpsc::channel(1).0 };
        let pin = |d: &'static str| iced::futures::executor::block_on(agent.request_pin_code(ObjectPath::from_static_str_unchecked(d)));
        assert!(pin("/org/bluez/hci0/dev_A").is_err());
        let pairing = Pairing::with("/org/bluez/hci0/dev_A");
        assert_eq!(pin("/org/bluez/hci0/dev_A").unwrap(), "0000");
        assert!(pin("/org/bluez/hci0/dev_B").is_err());
        drop(pairing);
        assert!(pin("/org/bluez/hci0/dev_A").is_err());
    }
}

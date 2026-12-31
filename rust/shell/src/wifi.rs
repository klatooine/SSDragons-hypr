//! Wi-Fi networks, through NetworkManager. The password goes straight to it over
//! D-Bus: it is never written down here nor given to another program.

use std::{collections::HashMap, thread, time::Duration};

use iced::futures::Stream;
use zbus::{
    blocking::{Connection, Proxy},
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
};

use crate::feeds::worker;

const NM: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const WIFI: &str = "802-11-wireless";
const SECURITY: &str = "802-11-wireless-security";

type Settings = HashMap<String, HashMap<String, OwnedValue>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security {
    Open,
    /// It is encrypted, but asks for nothing.
    Enhanced,
    Password,
    /// Only WPA3.
    Sae,
    /// Company networks and very old ones: they need more than a password.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Net {
    pub name: String,
    pub strength: u8,
    pub security: Security,
    pub in_use: bool,
    /// Connecting right now.
    pub joining: bool,
    /// Saved, but not around.
    pub away: bool,
    ssid: Vec<u8>,
    saved: Vec<OwnedObjectPath>,
    ap: Option<OwnedObjectPath>,
}

impl Net {
    pub fn is_saved(&self) -> bool {
        !self.saved.is_empty()
    }

    /// One that does not announce itself.
    pub fn hidden(name: &str, open: bool) -> Self {
        let security = if open { Security::Open } else { Security::Password };
        Self { name: name.to_owned(), strength: 0, security, in_use: false, joining: false, away: false, ssid: name.as_bytes().to_vec(), saved: Vec::new(), ap: None }
    }

    pub fn needs_password(&self) -> bool {
        !self.is_saved() && matches!(self.security, Security::Password | Security::Sae)
    }
}

/// What is known about the connection in use. What NetworkManager does not say stays empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Link {
    pub strength: u8,
    /// In MHz.
    pub frequency: u32,
    /// In kilobits per second.
    pub speed: u32,
    pub protection: String,
    /// With the size of the network: `192.168.1.20/24`.
    pub address: String,
    pub address6: String,
    pub router: String,
    pub dns: Vec<String>,
    /// The antenna, and the card of this computer.
    pub antenna: String,
    pub card: String,
}

impl Link {
    /// `5 GHz` and the channel.
    pub fn band(&self) -> Option<(&'static str, u32)> {
        let f = self.frequency;
        Some(match f {
            2484 => ("2.4", 14),
            2412..=2472 => ("2.4", (f - 2407) / 5),
            5955..=7115 => ("6", (f - 5950) / 5),
            5160..=5895 => ("5", (f - 5000) / 5),
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wifi {
    /// There is a card.
    pub there: bool,
    pub on: bool,
    pub nets: Vec<Net>,
    pub link: Option<Link>,
}

fn proxy<'a>(c: &Connection, path: impl TryInto<ObjectPath<'a>, Error: Into<zbus::Error>>, of: &'a str) -> zbus::Result<Proxy<'a>> {
    let interface = if of.is_empty() { NM.to_owned() } else { format!("{NM}.{of}") };
    zbus::blocking::proxy::Builder::new(c).destination(NM)?.path(path)?.interface(interface)?.cache_properties(zbus::proxy::CacheProperties::No).build()
}

fn security(flags: u32, wpa: u32, rsn: u32) -> Security {
    let all = wpa | rsn;
    let has = |bits: u32| all & bits != 0;
    match () {
        () if has(0x100) => Security::Password,
        () if has(0x400) => Security::Sae,
        () if has(0x200 | 0x2000) => Security::Other,
        () if has(0x800 | 0x1000) => Security::Enhanced,
        // Encrypted, but with neither: that is WEP.
        () if flags & 1 != 0 => Security::Other,
        () => Security::Open,
    }
}

/// How it is protected, by its usual name.
fn protection(flags: u32, wpa: u32, rsn: u32) -> &'static str {
    let has = |all: u32, bits: u32| all & bits != 0;
    match () {
        () if has(rsn, 0x2000) => "WPA3 Enterprise",
        () if has(wpa | rsn, 0x200) => "WPA Enterprise",
        () if has(rsn, 0x400) && has(rsn, 0x100) => "WPA2 / WPA3",
        () if has(rsn, 0x400) => "WPA3",
        () if has(rsn, 0x100) => "WPA2",
        () if has(wpa, 0x100) => "WPA",
        () if has(wpa | rsn, 0x800 | 0x1000) => "OWE",
        () if flags & 1 != 0 => "WEP",
        () => "",
    }
}

type Table = HashMap<String, OwnedValue>;

fn text(t: &Table, key: &str) -> Option<String> {
    String::try_from(t.get(key)?.try_clone().ok()?).ok()
}

fn link(c: &Connection, card: &OwnedObjectPath, ap: &OwnedObjectPath) -> zbus::Result<Link> {
    let antenna = proxy(c, ap.as_ref(), "AccessPoint")?;
    let device = proxy(c, card.as_ref(), "Device")?;
    let radio = proxy(c, card.as_ref(), "Device.Wireless")?;
    let number = |p: &Proxy<'_>, name: &str| p.get_property::<u32>(name).unwrap_or(0);
    let word = |p: &Proxy<'_>, name: &str| p.get_property::<String>(name).unwrap_or_default();
    let config = |which: &str, of: &'static str| {
        let path: OwnedObjectPath = device.get_property(which).ok()?;
        // "/" is none.
        (path.as_str() != "/").then(|| proxy(c, path.into_inner(), of).ok()).flatten()
    };
    let tables = |p: &Option<Proxy<'_>>, name: &str| p.as_ref().and_then(|p| p.get_property::<Vec<Table>>(name).ok()).unwrap_or_default();
    let address = |t: &Table| {
        let size = t.get("prefix").and_then(|v| u32::try_from(v).ok());
        text(t, "address").map(|a| size.map_or_else(|| a.clone(), |s| format!("{a}/{s}")))
    };
    let (four, six) = (config("Ip4Config", "IP4Config"), config("Ip6Config", "IP6Config"));
    Ok(Link {
        strength: antenna.get_property("Strength")?,
        frequency: number(&antenna, "Frequency"),
        speed: number(&radio, "Bitrate"),
        protection: protection(number(&antenna, "Flags"), number(&antenna, "WpaFlags"), number(&antenna, "RsnFlags")).to_owned(),
        address: tables(&four, "AddressData").iter().find_map(address).unwrap_or_default(),
        // The local one says nothing: every card has it.
        address6: tables(&six, "AddressData").iter().filter_map(|t| text(t, "address")).find(|a| !a.starts_with("fe80")).unwrap_or_default(),
        router: four.as_ref().map(|p| word(p, "Gateway")).unwrap_or_default(),
        dns: tables(&four, "NameserverData").iter().filter_map(|t| text(t, "address")).collect(),
        antenna: word(&antenna, "HwAddress"),
        card: word(&radio, "HwAddress"),
    })
}

fn card(c: &Connection) -> zbus::Result<Option<OwnedObjectPath>> {
    let all: Vec<OwnedObjectPath> = proxy(c, ROOT, "")?.call("GetDevices", &())?;
    Ok(all.into_iter().find(|d| proxy(c, d.as_ref(), "Device").and_then(|p| p.get_property::<u32>("DeviceType")).is_ok_and(|t| t == 2)))
}

fn saved(c: &Connection) -> zbus::Result<HashMap<Vec<u8>, Vec<OwnedObjectPath>>> {
    let mut all: HashMap<_, Vec<_>> = HashMap::new();
    let paths: Vec<OwnedObjectPath> = proxy(c, format!("{ROOT}/Settings"), "Settings")?.call("ListConnections", &())?;
    for path in paths {
        let Ok(s) = proxy(c, path.as_ref(), "Settings.Connection")?.call::<_, _, Settings>("GetSettings", &()) else { continue };
        if let Some(ssid) = s.get(WIFI).and_then(|w| w.get("ssid")).and_then(|v| Vec::<u8>::try_from(v.try_clone().ok()?).ok()) {
            all.entry(ssid).or_default().push(path);
        }
    }
    Ok(all)
}

fn look(c: &Connection) -> zbus::Result<Wifi> {
    let on = proxy(c, ROOT, "")?.get_property("WirelessEnabled")?;
    let Some(card) = card(c)? else { return Ok(Wifi { there: false, on, nets: Vec::new(), link: None }) };
    let radio = proxy(c, card.as_ref(), "Device.Wireless")?;
    let current = radio.get_property::<OwnedObjectPath>("ActiveAccessPoint").ok();
    // From 40 to 90 it is on its way; 100 is connected.
    let state: u32 = proxy(c, card.as_ref(), "Device")?.get_property("State")?;
    let mut saved = saved(c)?;
    let mut nets: Vec<Net> = Vec::new();
    for ap in radio.call::<_, _, Vec<OwnedObjectPath>>("GetAllAccessPoints", &())? {
        // It may be gone between one question and the next.
        let Ok(p) = proxy(c, ap.as_ref(), "AccessPoint") else { continue };
        let (Ok(ssid), Ok(strength)) = (p.get_property::<Vec<u8>>("Ssid"), p.get_property::<u8>("Strength")) else { continue };
        if ssid.iter().all(|b| *b == 0) {
            continue;
        }
        let flags = |name: &str| p.get_property::<u32>(name).unwrap_or(0);
        let security = security(flags("Flags"), flags("WpaFlags"), flags("RsnFlags"));
        drop(p);
        let here = current.as_ref() == Some(&ap);
        let new = Net {
            name: String::from_utf8_lossy(&ssid).into_owned(),
            strength,
            security,
            in_use: here && state == 100,
            joining: here && (40..100).contains(&state),
            away: false,
            saved: saved.get(&ssid).cloned().unwrap_or_default(),
            ap: Some(ap),
            ssid,
        };
        // The same network may have several antennas: the best one stays.
        match nets.iter_mut().find(|n| n.ssid == new.ssid) {
            Some(n) => {
                let (in_use, joining) = (n.in_use || new.in_use, n.joining || new.joining);
                if new.strength > n.strength {
                    *n = new;
                }
                (n.in_use, n.joining) = (in_use, joining);
            }
            None => nets.push(new),
        }
    }
    for n in &nets {
        saved.remove(&n.ssid);
    }
    nets.extend(saved.into_iter().map(|(ssid, saved)| Net { away: true, saved, ..Net { ssid: ssid.clone(), ..Net::hidden(&String::from_utf8_lossy(&ssid), false) } }));
    nets.sort_by(|a, b| (b.in_use, b.joining, a.away, !a.is_saved(), b.strength / 10, &a.name).cmp(&(a.in_use, a.joining, b.away, !b.is_saved(), a.strength / 10, &b.name)));
    let link = current.filter(|_| state == 100).and_then(|ap| link(c, &card, &ap).inspect_err(|e| eprintln!("Wi-Fi: {e}")).ok());
    Ok(Wifi { there: true, on, nets, link })
}

/// The networks around, while the panel is open.
pub fn watch() -> impl Stream<Item = Wifi> {
    worker("wifi", |emit| {
        let Ok(c) = Connection::system() else { return };
        for round in 0u32.. {
            if round.is_multiple_of(6) {
                let _ = scan(&c);
            }
            let now = look(&c).inspect_err(|e| eprintln!("Wi-Fi: {e}"));
            if !emit(now.unwrap_or_default()) {
                return;
            }
            thread::sleep(Duration::from_secs(2));
        }
    })
}

fn scan(c: &Connection) -> zbus::Result<()> {
    if let Some(card) = card(c)? {
        proxy(c, card.as_ref(), "Device.Wireless")?.call_method("RequestScan", &(HashMap::<&str, Value<'_>>::new(),))?;
    }
    Ok(())
}

pub fn turn(on: bool) -> zbus::Result<()> {
    let c = Connection::system()?;
    Ok(proxy(&c, ROOT, "")?.set_property("WirelessEnabled", on)?)
}

pub fn disconnect() -> zbus::Result<()> {
    let c = Connection::system()?;
    if let Some(card) = card(&c)? {
        proxy(&c, card.as_ref(), "Device")?.call_method("Disconnect", &())?;
    }
    Ok(())
}

pub fn forget(n: &Net) -> zbus::Result<()> {
    let c = Connection::system()?;
    for path in &n.saved {
        proxy(&c, path.as_ref(), "Settings.Connection")?.call_method("Delete", &())?;
    }
    Ok(())
}

/// Waits until it is connected or not. `false`: it could not be.
pub fn connect(n: &Net, password: &str) -> zbus::Result<bool> {
    let c = Connection::system()?;
    let Some(card) = card(&c)? else { return Ok(false) };
    let manager = proxy(&c, ROOT, "")?;
    let nowhere = ObjectPath::try_from("/")?;
    if let Some(s) = n.saved.first() {
        let active: OwnedObjectPath = manager.call("ActivateConnection", &(s, &card, &nowhere))?;
        return Ok(settled(&c, &active));
    }
    let mut radio: HashMap<&str, Value<'_>> = HashMap::from([("ssid", n.ssid.clone().into())]);
    if n.ap.is_none() {
        radio.insert("hidden", true.into());
    }
    let mut settings = HashMap::from([("connection", HashMap::from([("id", Value::from(n.name.as_str())), ("type", WIFI.into())])), (WIFI, radio)]);
    match n.security {
        Security::Password => drop(settings.insert(SECURITY, HashMap::from([("key-mgmt", "wpa-psk".into()), ("psk", password.into())]))),
        Security::Sae => drop(settings.insert(SECURITY, HashMap::from([("key-mgmt", "sae".into()), ("psk", password.into())]))),
        Security::Enhanced => drop(settings.insert(SECURITY, HashMap::from([("key-mgmt", "owe".into())]))),
        Security::Open | Security::Other => {}
    }
    let ap = n.ap.as_ref().map_or(nowhere, |a| a.as_ref());
    let (new, active): (OwnedObjectPath, OwnedObjectPath) = manager.call("AddAndActivateConnection", &(settings, &card, ap))?;
    let done = settled(&c, &active);
    if !done {
        // With a wrong password it would stay saved and fail forever.
        let _ = proxy(&c, new.as_ref(), "Settings.Connection")?.call_method("Delete", &());
    }
    Ok(done)
}

fn settled(c: &Connection, active: &OwnedObjectPath) -> bool {
    for _ in 0..150 {
        match proxy(c, active.as_ref(), "Connection.Active").and_then(|p| p.get_property::<u32>("State")) {
            Ok(2) => return true,
            Ok(0 | 1) => thread::sleep(Duration::from_millis(300)),
            // It failed, and NetworkManager has already dropped it.
            _ => return false,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{Link, Security, protection, security};

    #[test]
    fn bands_and_channels() {
        let band = |frequency| Link { frequency, ..Link::default() }.band();
        assert_eq!((band(2412), band(2484), band(5180)), (Some(("2.4", 1)), Some(("2.4", 14)), Some(("5", 36))));
        assert_eq!((band(5955), band(0)), (Some(("6", 1)), None));
        assert_eq!((protection(1, 0, 0x188), protection(1, 0, 0x588), protection(1, 0, 0x488)), ("WPA2", "WPA2 / WPA3", "WPA3"));
        assert_eq!((protection(1, 0, 0), protection(0, 0, 0)), ("WEP", ""));
    }

    #[test]
    fn kinds_of_network() {
        assert_eq!(security(0, 0, 0), Security::Open);
        assert_eq!(security(1, 0, 0), Security::Other);
        assert_eq!(security(1, 0, 0x188), Security::Password);
        assert_eq!(security(1, 0, 0x500), Security::Password);
        assert_eq!(security(1, 0, 0x488), Security::Sae);
        assert_eq!(security(1, 0, 0x288), Security::Other);
        assert_eq!(security(0, 0, 0x800), Security::Enhanced);
    }
}

//! The statistics in the bar. Everything comes from files the Linux kernel
//! already offers, without running programs; NVIDIA cards, from their own library.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

use nvml_wrapper::{Nvml, enum_wrappers::device::TemperatureSensor};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Reading {
    pub cpu: Option<f32>,
    pub cpu_temp: Option<f32>,
    pub gpu: Option<f32>,
    pub gpu_temp: Option<f32>,
    pub ram_used: Option<u64>,
    pub ram_total: Option<u64>,
    pub disk_used: Option<u64>,
    pub disk_total: Option<u64>,
    pub cpu_watts: Option<f32>,
    pub gpu_watts: Option<f32>,
    pub watts: Option<Watts>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Watts {
    /// What is leaving the battery: the real draw of the whole computer.
    Real(f32),
    /// Processor and graphics measured, plus a fixed amount for the rest.
    Estimated(f32),
}

/// Two readings of a counter that only grows.
#[derive(Clone, Copy)]
struct Counter {
    value: u64,
    when: Instant,
}

pub struct Sensor {
    root: PathBuf,
    other_watts: f32,
    nvidia: Option<Nvml>,
    cpu_temp_path: Option<PathBuf>,
    amd: Option<PathBuf>,
    rc6: Option<PathBuf>,
    cpu_before: Option<(u64, u64)>,
    rc6_before: Option<Counter>,
    energy_before: Option<Counter>,
}

pub(crate) fn text(path: &Path) -> Option<String> {
    Some(fs::read_to_string(path).ok()?.trim().to_owned())
}

pub(crate) fn integer(path: &Path) -> Option<u64> {
    text(path)?.parse().ok()
}

pub(crate) fn children(path: &Path) -> Vec<PathBuf> {
    let mut v: Vec<_> = fs::read_dir(path).into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.sort();
    v
}

impl Sensor {
    pub fn new(other_watts: u16) -> Self {
        Self::at(Path::new("/"), other_watts, Nvml::init().ok())
    }

    fn at(root: &Path, other_watts: u16, nvidia: Option<Nvml>) -> Self {
        let mut s = Self {
            root: root.to_owned(),
            other_watts: other_watts.into(),
            nvidia,
            cpu_temp_path: None,
            amd: None,
            rc6: None,
            cpu_before: None,
            rc6_before: None,
            energy_before: None,
        };
        s.cpu_temp_path = s.find_cpu_temp();
        for card in children(&s.root.join("sys/class/drm")) {
            let busy = card.join("device/gpu_busy_percent");
            if s.amd.is_none() && busy.is_file() {
                s.amd = Some(card.join("device"));
            }
            let idle_time = card.join("gt/gt0/rc6_residency_ms");
            if s.rc6.is_none() && idle_time.is_file() {
                s.rc6 = Some(idle_time);
            }
        }
        s
    }

    fn find_cpu_temp(&self) -> Option<PathBuf> {
        for sensor in children(&self.root.join("sys/class/hwmon")) {
            let label = match text(&sensor.join("name")).as_deref() {
                Some("coretemp") => "Package id 0",
                Some("k10temp") => "Tctl",
                _ => continue,
            };
            let from_label = children(&sensor).into_iter().find_map(|f| {
                let name = f.file_name()?.to_str()?.strip_suffix("_label")?.to_owned();
                (text(&f)? == label).then(|| sensor.join(format!("{name}_input")))
            });
            return Some(from_label.unwrap_or_else(|| sensor.join("temp1_input")));
        }
        None
    }

    pub fn read_now(&mut self) -> Reading {
        self.read_at(Instant::now())
    }

    fn read_at(&mut self, now: Instant) -> Reading {
        let mut m = Reading {
            cpu: self.cpu(),
            cpu_temp: self.cpu_temp_path.as_deref().and_then(integer).map(|t| t as f32 / 1000.0),
            cpu_watts: self.cpu_watts(now),
            ..Reading::default()
        };
        if let Some((total, free)) = self.ram() {
            (m.ram_total, m.ram_used) = (Some(total), Some(total.saturating_sub(free)));
        }
        if let Ok(d) = rustix::fs::statvfs(&self.root) {
            m.disk_total = Some(d.f_blocks * d.f_frsize);
            m.disk_used = Some(d.f_blocks.saturating_sub(d.f_bfree) * d.f_frsize);
        }
        self.gpu(&mut m, now);
        m.watts = self.bateria().map(Watts::Real).or_else(|| {
            let measured = m.cpu_watts.into_iter().chain(m.gpu_watts).reduce(|a, b| a + b)?;
            Some(Watts::Estimated(measured + self.other_watts))
        });
        m
    }

    fn cpu(&mut self) -> Option<f32> {
        let stat = fs::read_to_string(self.root.join("proc/stat")).ok()?;
        let fields: Vec<u64> = stat.lines().next()?.strip_prefix("cpu ")?.split_whitespace().take(8).filter_map(|n| n.parse().ok()).collect();
        let total: u64 = fields.iter().sum();
        let idle = fields.get(3)? + fields.get(4)?;
        let (t0, p0) = self.cpu_before.replace((total, idle))?;
        let (dt, dp) = (total.checked_sub(t0)?, idle.saturating_sub(p0));
        (dt > 0).then(|| (dt.saturating_sub(dp)) as f32 * 100.0 / dt as f32)
    }

    fn ram(&self) -> Option<(u64, u64)> {
        let info = fs::read_to_string(self.root.join("proc/meminfo")).ok()?;
        let field = |name: &str| -> Option<u64> {
            let line = info.lines().find_map(|l| l.strip_prefix(name))?;
            Some(line.split_whitespace().next()?.parse::<u64>().ok()? * 1024)
        };
        Some((field("MemTotal:")?, field("MemAvailable:")?))
    }

    fn gpu(&mut self, m: &mut Reading, now: Instant) {
        if let Some(d) = self.nvidia.as_ref().and_then(|n| n.device_by_index(0).ok()) {
            m.gpu = d.utilization_rates().ok().map(|u| u.gpu as f32);
            m.gpu_temp = d.temperature(TemperatureSensor::Gpu).ok().map(|t| t as f32);
            m.gpu_watts = d.power_usage().ok().map(|mw| mw as f32 / 1000.0);
        } else if let Some(d) = &self.amd {
            m.gpu = integer(&d.join("gpu_busy_percent")).map(|p| p as f32);
            if let Some(h) = children(&d.join("hwmon")).first() {
                m.gpu_temp = integer(&h.join("temp1_input")).map(|t| t as f32 / 1000.0);
                m.gpu_watts = integer(&h.join("power1_average")).map(|w| w as f32 / 1e6);
            }
        } else if let Some(value) = self.rc6.as_deref().and_then(integer) {
            // Intel counts the time it spends asleep; the rest is work.
            let before = self.rc6_before.replace(Counter { value, when: now });
            if let Some((ms, span)) = before.and_then(|a| progress(a, value, now)) {
                m.gpu = Some((100.0 - ms as f32 / (span * 10.0)).clamp(0.0, 100.0));
            }
        }
    }

    fn cpu_watts(&mut self, now: Instant) -> Option<f32> {
        // Only root can read the energy counter, for security. Our service leaves the
        // figure here, already rounded.
        if let Some(w) = text(&self.root.join("run/drg/cpu-watts")).and_then(|t| t.parse().ok()) {
            return Some(w);
        }
        self.cpu_energy(now)
    }

    fn cpu_energy(&mut self, now: Instant) -> Option<f32> {
        let value = integer(&self.root.join("sys/class/powercap/intel-rapl:0/energy_uj"))?;
        let before = self.energy_before.replace(Counter { value, when: now })?;
        let (uj, span) = progress(before, value, now)?;
        Some((uj as f64 / 1e6 / f64::from(span)) as f32)
    }

    fn bateria(&self) -> Option<f32> {
        for f in children(&self.root.join("sys/class/power_supply")) {
            if text(&f.join("type")).as_deref() != Some("Battery") || text(&f.join("status")).as_deref() != Some("Discharging") {
                continue;
            }
            if let Some(uw) = integer(&f.join("power_now")) {
                return Some(uw as f32 / 1e6);
            }
            let (ua, uv) = (integer(&f.join("current_now"))?, integer(&f.join("voltage_now"))?);
            return Some((ua as f64 * uv as f64 / 1e12) as f32);
        }
        None
    }
}

/// Whether the computer is running on battery right now.
pub fn on_battery() -> bool {
    discharging(Path::new("/sys/class/power_supply"))
}

/// Mice and headsets have batteries too, but not the computer's.
fn discharging(all: &Path) -> bool {
    children(all).iter().any(|f| text(&f.join("scope")).as_deref() != Some("Device") && text(&f.join("status")).as_deref() == Some("Discharging"))
}

/// Whether it is a Mac.
pub fn is_mac() -> bool {
    text(Path::new("/sys/class/dmi/id/sys_vendor")).is_some_and(|v| v.starts_with("Apple"))
}

/// The Apple keyboards plugged in, named the way Hyprland does.
pub fn apple_keyboards() -> Vec<String> {
    apple_names(&fs::read_to_string("/proc/bus/input/devices").unwrap_or_default())
}

fn apple_names(devices: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    // One block per device, with a line for its name and another for what it handles.
    for block in devices.split("\n\n").filter(|b| b.lines().any(|l| l.starts_with("H:") && l.contains("kbd"))) {
        let name = device_name(block);
        if name.starts_with("Apple") {
            let name = name.to_lowercase().replace(' ', "-");
            if !all.contains(&name) {
                all.push(name);
            }
        }
    }
    all
}

fn device_name(block: &str) -> &str {
    block.lines().find_map(|l| l.strip_prefix("N: Name=\"")?.strip_suffix('"')).unwrap_or_default()
}

/// The touchpads, named the way Hyprland does.
pub fn touchpads() -> Vec<String> {
    let all = fs::read_to_string("/proc/bus/input/devices").unwrap_or_default();
    all.split("\n\n").filter(|b| is_touchpad(b)).map(|b| device_name(b).to_lowercase().replace(' ', "-")).collect()
}

/// What the mice that are plugged in are called.
pub fn mice() -> Vec<String> {
    mouse_names(&fs::read_to_string("/proc/bus/input/devices").unwrap_or_default())
}

fn mouse_names(devices: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for b in devices.split("\n\n") {
        let last = |what: &str| b.lines().find_map(|l| l.strip_prefix(what)?.split_whitespace().last()).and_then(|w| u64::from_str_radix(w, 16).ok()).unwrap_or_default();
        let name = device_name(b).to_owned();
        // It moves both ways and is plugged in somewhere: some programs make one up.
        if last("B: REL=") & 3 == 3 && !b.contains("Sysfs=/devices/virtual/") && !name.is_empty() && !all.contains(&name) {
            all.push(name);
        }
    }
    all
}

/// A touchpad, and not a drawing tablet, which also points without a screen.
pub fn has_touchpad() -> bool {
    fs::read_to_string("/proc/bus/input/devices").is_ok_and(|d| d.split("\n\n").any(is_touchpad))
}

fn is_touchpad(block: &str) -> bool {
    let bits = |what: &str| block.lines().find_map(|l| l.strip_prefix("B: ")?.strip_prefix(what)).unwrap_or_default();
    // Words of 64 bits in hexadecimal, the last one first.
    let has = |bits: &str, n: usize| bits.split_whitespace().rev().nth(n / 64).and_then(|w| u64::from_str_radix(w, 16).ok()).is_some_and(|w| w >> (n % 64) & 1 == 1);
    // INPUT_PROP_POINTER, BTN_TOOL_FINGER and BTN_TOOL_PEN, in the kernel.
    let keys = bits("KEY=");
    has(bits("PROP="), 0) && has(keys, 0x145) && !has(keys, 0x140)
}

/// How much the counter grew and in how many seconds. Nothing if it wrapped around.
fn progress(before: Counter, value: u64, now: Instant) -> Option<(u64, f32)> {
    let span = now.saturating_duration_since(before.when).as_secs_f32();
    let grown = value.checked_sub(before.value)?;
    (span > 0.05).then_some((grown, span))
}

/// Reads the processor's draw for the service. Needs root.
pub struct CpuMeter(Sensor);

impl CpuMeter {
    pub fn new() -> Self {
        Self(Sensor::at(Path::new("/"), 0, None))
    }

    pub fn watts(&mut self) -> Option<f32> {
        self.0.cpu_energy(Instant::now())
    }
}

impl Default for CpuMeter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path, time::{Duration, Instant}};

    use super::{Sensor, Watts, discharging};

    fn put(root: &Path, path: &str, text: &str) {
        let r = root.join(path);
        fs::create_dir_all(r.parent().unwrap()).unwrap();
        fs::write(r, text).unwrap();
    }

    fn near(a: Option<f32>, b: f32) {
        assert!((a.expect("no reading") - b).abs() < 0.05, "{a:?} != {b}");
    }

    #[test]
    fn the_battery_of_the_mouse_does_not_count() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        put(r, "mouse/scope", "Device\n");
        put(r, "mouse/status", "Discharging\n");
        put(r, "BAT0/status", "Charging\n");
        assert!(!discharging(r));
        put(r, "BAT0/status", "Discharging\n");
        assert!(discharging(r));
    }

    #[test]
    fn intel_laptop_on_battery() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        put(r, "proc/stat", "cpu  100 0 100 700 100 0 0 0 0 0\ncpu0 1 1 1 1\n");
        put(r, "proc/meminfo", "MemTotal:       16000000 kB\nMemFree: 1 kB\nMemAvailable:   12000000 kB\n");
        put(r, "sys/class/hwmon/hwmon0/name", "BAT0\n");
        put(r, "sys/class/hwmon/hwmon3/name", "coretemp\n");
        put(r, "sys/class/hwmon/hwmon3/temp1_label", "Core 0\n");
        put(r, "sys/class/hwmon/hwmon3/temp1_input", "51000\n");
        put(r, "sys/class/hwmon/hwmon3/temp2_label", "Package id 0\n");
        put(r, "sys/class/hwmon/hwmon3/temp2_input", "56500\n");
        put(r, "sys/class/drm/card1/gt/gt0/rc6_residency_ms", "10000\n");
        put(r, "sys/class/power_supply/ADP1/type", "Mains\n");
        put(r, "sys/class/power_supply/BAT0/type", "Battery\n");
        put(r, "sys/class/power_supply/BAT0/status", "Discharging\n");
        put(r, "sys/class/power_supply/BAT0/current_now", "1500000\n");
        put(r, "sys/class/power_supply/BAT0/voltage_now", "11400000\n");

        let mut s = Sensor::at(r, 25, None);
        let t0 = Instant::now();
        let m = s.read_at(t0);
        assert_eq!((m.cpu, m.gpu), (None, None));
        near(m.cpu_temp, 56.5);
        assert_eq!(m.ram_used, Some(4_000_000 * 1024));
        assert_eq!(m.watts, Some(Watts::Real(17.1)));

        put(r, "proc/stat", "cpu  150 0 100 850 100 0 0 0 0 0\n");
        put(r, "sys/class/drm/card1/gt/gt0/rc6_residency_ms", "11500\n");
        let m = s.read_at(t0 + Duration::from_secs(2));
        near(m.cpu, 25.0);
        near(m.gpu, 25.0);
    }

    #[test]
    fn desktop_adds_what_it_measures() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        put(r, "sys/class/drm/card0/device/gpu_busy_percent", "8\n");
        put(r, "sys/class/drm/card0/device/hwmon/hwmon2/temp1_input", "41000\n");
        put(r, "sys/class/drm/card0/device/hwmon/hwmon2/power1_average", "31000000\n");
        put(r, "sys/class/powercap/intel-rapl:0/energy_uj", "1000000\n");
        let mut s = Sensor::at(r, 25, None);
        let t0 = Instant::now();
        assert_eq!(s.read_at(t0).watts, Some(Watts::Estimated(56.0)));
        put(r, "sys/class/powercap/intel-rapl:0/energy_uj", "77000000\n");
        let m = s.read_at(t0 + Duration::from_secs(2));
        near(m.cpu_watts, 38.0);
        assert_eq!(m.watts, Some(Watts::Estimated(94.0)));
        // The counter wraps around: that reading is skipped rather than made up.
        put(r, "sys/class/powercap/intel-rapl:0/energy_uj", "5\n");
        assert_eq!(s.read_at(t0 + Duration::from_secs(4)).cpu_watts, None);
        put(r, "run/drg/cpu-watts", "40\n");
        assert_eq!(s.read_at(t0 + Duration::from_secs(6)).cpu_watts, Some(40.0));
    }

    #[test]
    fn keyboards_from_apple() {
        let devices = "I: Bus=0003 Vendor=05ac\nN: Name=\"Apple Inc. Apple Internal Keyboard / Trackpad\"\nH: Handlers=sysrq kbd event5 leds\n\nN: Name=\"Apple Mouse\"\nH: Handlers=mouse0 event6\n\nN: Name=\"Power Button\"\nH: Handlers=kbd event0\n";
        assert_eq!(super::apple_names(devices), ["apple-inc.-apple-internal-keyboard-/-trackpad"]);
    }

    #[test]
    fn names_of_mice() {
        let one = |name: &str, path: &str, rel: &str| format!("I: Bus=0003\nN: Name=\"{name}\"\nS: Sysfs=/devices/{path}/input/input9\nB: EV=17\nB: REL={rel}\n");
        let devices = [one("Logitech G Pro", "pci0000:00/usb1", "1943"), one("Logitech G Pro", "pci0000:00/usb2", "1943"), one("A keyboard", "pci0000:00/usb1", "1040"), one("made up", "virtual", "3")].join("\n");
        assert_eq!(super::mouse_names(&devices), ["Logitech G Pro"]);
    }

    #[test]
    fn touchpads() {
        let with = |prop: &str, key: &str| super::is_touchpad(&format!("N: Name=\"x\"\nB: PROP={prop}\nB: KEY={key}\nB: ABS=3"));
        // That of a MacBook, a mouse, a drawing tablet and a keyboard.
        assert!(with("5", "e520 10000 0 0 0 0"));
        assert!(!with("0", "1f0000 0 0 0 0") && !with("1", "1c21 10000 0 0 0 0") && !with("0", "10000 0 0 0 fffffffffffffffe"));
    }

    #[test]
    fn bare_machine() {
        let d = tempfile::tempdir().unwrap();
        let m = Sensor::at(d.path(), 25, None).read_now();
        assert_eq!((m.cpu, m.cpu_temp, m.gpu, m.watts), (None, None, None, None));
    }
}

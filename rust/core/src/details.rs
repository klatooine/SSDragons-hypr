//! Everything the system panel shows: each core, the swap, the disks, the
//! fans and what is using the computer. It is only read while the panel is open.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

use nvml_wrapper::{Nvml, enum_wrappers::device::Clock};

use crate::system::{children, integer, text};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Details {
    pub cpu: String,
    pub cores: Vec<Core>,
    pub governor: String,
    /// Average number of programs waiting, over 1, 5 and 15 minutes.
    pub load: Vec<f32>,
    pub threads: Option<u64>,
    pub gpu: Graphics,
    pub memory: Memory,
    pub disks: Vec<Disk>,
    /// Bytes per second.
    pub disk_read: Option<f32>,
    pub disk_write: Option<f32>,
    pub received: Option<f32>,
    pub sent: Option<f32>,
    /// Name, turns per minute and, if known, the most it can reach.
    pub fans: Vec<(String, u64, Option<u64>)>,
    pub by_cpu: Vec<Program>,
    pub by_memory: Vec<Program>,
    pub kernel: String,
}

/// A thread of the processor, as Linux counts them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Core {
    pub usage: Option<f32>,
    pub mhz: Option<u64>,
    /// Two threads of the same core share it.
    pub temp: Option<f32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Graphics {
    pub name: String,
    pub driver: String,
    pub mhz: Option<u64>,
    pub max_mhz: Option<u64>,
    pub memory_used: Option<u64>,
    pub memory_total: Option<u64>,
    pub fan_percent: Option<u32>,
    pub watts_limit: Option<f32>,
}

/// In bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Memory {
    pub total: u64,
    pub programs: u64,
    pub cache: u64,
    pub free: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    /// The swap is compressed memory, not a disk.
    pub zram: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    pub place: String,
    pub model: String,
    pub kind: String,
    pub used: u64,
    pub total: u64,
    pub temp: Option<u64>,
}

/// All the processes of one program together.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Program {
    pub name: String,
    /// 100 is one whole core.
    pub cpu: f32,
    pub memory: u64,
}

type Times = (u64, u64);

pub struct Inspector {
    root: PathBuf,
    nvidia: Option<Nvml>,
    before: Option<Instant>,
    cores: Vec<Times>,
    io: Option<(u64, u64)>,
    net: Option<(u64, u64)>,
    programs: HashMap<u32, u64>,
    gpu_name: Option<String>,
}

impl Inspector {
    pub fn new() -> Self {
        Self::at(Path::new("/"), Nvml::init().ok())
    }

    fn at(root: &Path, nvidia: Option<Nvml>) -> Self {
        Self { root: root.to_owned(), nvidia, before: None, cores: Vec::new(), io: None, net: None, programs: HashMap::new(), gpu_name: None }
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap_or_default()
    }

    pub fn look(&mut self) -> Details {
        self.look_at(Instant::now())
    }

    fn look_at(&mut self, now: Instant) -> Details {
        let span = self.before.replace(now).map(|b| now.saturating_duration_since(b).as_secs_f32()).filter(|s| *s > 0.05);
        let info = self.read("proc/cpuinfo");
        let load = self.read("proc/loadavg");
        let mut words = load.split_whitespace();
        let averages = words.by_ref().take(3).filter_map(|n| n.parse().ok()).collect();
        let rate = |before: Option<(u64, u64)>, after: Option<(u64, u64)>| {
            let ((a0, b0), (a1, b1), s) = (before?, after?, span?);
            Some((a1.saturating_sub(a0) as f32 / s, b1.saturating_sub(b0) as f32 / s))
        };
        let (io, net) = (self.disk_bytes(), self.net_bytes());
        let disk_rate = rate(std::mem::replace(&mut self.io, io), io);
        let net_rate = rate(std::mem::replace(&mut self.net, net), net);
        let programs = self.programs(span);
        let top = |by: fn(&Program) -> f64| {
            let mut v = programs.clone();
            v.sort_by(|a, b| by(b).total_cmp(&by(a)));
            v.truncate(6);
            v
        };
        Details {
            cpu: info.lines().find_map(|l| l.strip_prefix("model name")).and_then(|l| l.split_once(':')).map(|(_, n)| tidy(n)).unwrap_or_default(),
            cores: self.cores(),
            governor: self.read("sys/devices/system/cpu/cpu0/cpufreq/scaling_governor").trim().to_owned(),
            load: averages,
            threads: words.next().and_then(|t| t.split_once('/')?.1.parse().ok()),
            gpu: self.graphics(),
            memory: self.memory(),
            disks: self.disks(),
            disk_read: disk_rate.map(|r| r.0),
            disk_write: disk_rate.map(|r| r.1),
            received: net_rate.map(|r| r.0),
            sent: net_rate.map(|r| r.1),
            fans: self.fans(),
            by_cpu: top(|p| p.cpu.into()),
            by_memory: top(|p| p.memory as f64),
            kernel: self.read("proc/sys/kernel/osrelease").trim().to_owned(),
        }
    }

    fn cores(&mut self) -> Vec<Core> {
        let mut now = Vec::new();
        for line in self.read("proc/stat").lines().filter(|l| l.starts_with("cpu") && !l.starts_with("cpu ")) {
            let n: Vec<u64> = line.split_whitespace().skip(1).take(8).filter_map(|n| n.parse().ok()).collect();
            now.push((n.iter().sum::<u64>(), n.get(3).unwrap_or(&0) + n.get(4).unwrap_or(&0)));
        }
        let before = std::mem::replace(&mut self.cores, now.clone());
        let temps = self.core_temps();
        let cpus = self.root.join("sys/devices/system/cpu");
        now.iter()
            .enumerate()
            .map(|(i, (total, idle))| {
                let usage = before.get(i).filter(|_| before.len() == now.len()).and_then(|(t0, i0)| {
                    let all = total.checked_sub(*t0).filter(|d| *d > 0)?;
                    Some(all.saturating_sub(idle.saturating_sub(*i0)) as f32 * 100.0 / all as f32)
                });
                let dir = cpus.join(format!("cpu{i}"));
                Core {
                    usage,
                    mhz: integer(&dir.join("cpufreq/scaling_cur_freq")).map(|k| k / 1000),
                    temp: integer(&dir.join("topology/core_id")).and_then(|id| temps.get(&id).copied()),
                }
            })
            .collect()
    }

    /// Intel gives one figure per core. AMD only one for the whole chip.
    fn core_temps(&self) -> HashMap<u64, f32> {
        let mut all = HashMap::new();
        for sensor in self.sensors("coretemp") {
            for (label, value) in labelled(&sensor, "temp") {
                if let Some(id) = label.strip_prefix("Core ").and_then(|n| n.parse().ok()) {
                    all.insert(id, value as f32 / 1000.0);
                }
            }
        }
        all
    }

    fn sensors(&self, name: &str) -> Vec<PathBuf> {
        children(&self.root.join("sys/class/hwmon")).into_iter().filter(|s| text(&s.join("name")).as_deref() == Some(name)).collect()
    }

    fn fans(&self) -> Vec<(String, u64, Option<u64>)> {
        let mut all = Vec::new();
        for sensor in children(&self.root.join("sys/class/hwmon")) {
            for f in children(&sensor) {
                let Some(base) = f.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix("_input")).filter(|n| n.starts_with("fan")) else { continue };
                let Some(rpm) = integer(&f) else { continue };
                let label = text(&sensor.join(format!("{base}_label"))).filter(|l| !l.is_empty()).unwrap_or_default();
                let max = integer(&sensor.join(format!("{base}_max"))).filter(|m| *m > 0);
                // Boards list connectors with nothing plugged in: they never turn.
                if rpm > 0 || max.is_some() {
                    all.push((label, rpm, max));
                }
            }
        }
        all
    }

    fn memory(&self) -> Memory {
        let info = self.read("proc/meminfo");
        let field = |name: &str| info.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':')).and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0) * 1024;
        let (total, available, free) = (field("MemTotal"), field("MemAvailable"), field("MemFree"));
        let swap_total = field("SwapTotal");
        Memory {
            total,
            programs: total.saturating_sub(available),
            cache: available.saturating_sub(free),
            free: free.min(available),
            swap_used: swap_total.saturating_sub(field("SwapFree")),
            swap_total,
            zram: self.read("proc/swaps").lines().any(|l| l.starts_with("/dev/zram")),
        }
    }

    fn disks(&self) -> Vec<Disk> {
        let mut all: Vec<Disk> = Vec::new();
        for Mount { device, place, kind, .. } in mounts(&self.read("proc/self/mounts")) {
            let Ok(s) = rustix::fs::statvfs(self.root.join(place.trim_start_matches('/'))) else { continue };
            let block = self.block_of(&device);
            all.push(Disk {
                model: block.as_ref().and_then(|b| text(&b.join("device/model"))).map(|m| tidy(&m)).unwrap_or_default(),
                temp: block.as_ref().and_then(|b| self.disk_temp(b)),
                place,
                kind,
                used: s.f_blocks.saturating_sub(s.f_bfree) * s.f_frsize,
                total: s.f_blocks * s.f_frsize,
            });
        }
        all
    }

    /// The physical disk under a partition, an encrypted volume or both.
    fn block_of(&self, device: &str) -> Option<PathBuf> {
        let real = fs::canonicalize(self.root.join(device.trim_start_matches('/'))).ok()?;
        let mut dir = fs::canonicalize(self.root.join("sys/class/block").join(real.file_name()?)).ok()?;
        for _ in 0..4 {
            if let Some(under) = children(&dir.join("slaves")).first() {
                dir = fs::canonicalize(under).ok()?;
            } else if dir.join("partition").exists() {
                dir = dir.parent()?.to_owned();
            } else {
                break;
            }
        }
        Some(dir)
    }

    fn disk_temp(&self, block: &Path) -> Option<u64> {
        let near = [block.join("device/hwmon"), block.join("device/device/hwmon")];
        let direct = near.iter().flat_map(|d| children(d)).chain(children(&block.join("device")).into_iter().filter(|c| c.file_name().is_some_and(|n| n.to_string_lossy().starts_with("hwmon"))));
        direct.into_iter().find_map(|h| integer(&h.join("temp1_input"))).map(|t| t / 1000)
    }

    /// Read and written since boot, by whole disks only.
    fn disk_bytes(&self) -> Option<(u64, u64)> {
        let mut sum = None;
        for line in self.read("proc/diskstats").lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            let (Some(name), Some(read), Some(written)) = (f.get(2), f.get(5).and_then(|n| n.parse::<u64>().ok()), f.get(9).and_then(|n| n.parse::<u64>().ok())) else { continue };
            // A physical disk has a "device" link; partitions and mapped volumes do not.
            if self.root.join("sys/block").join(name).join("device").exists() {
                let (r, w) = sum.unwrap_or((0, 0));
                sum = Some((r + read * 512, w + written * 512));
            }
        }
        sum
    }

    fn net_bytes(&self) -> Option<(u64, u64)> {
        let mut sum = None;
        for c in children(&self.root.join("sys/class/net")).iter().filter(|c| c.join("device").exists()) {
            if let (Some(rx), Some(tx)) = (integer(&c.join("statistics/rx_bytes")), integer(&c.join("statistics/tx_bytes"))) {
                let (r, t) = sum.unwrap_or((0, 0));
                sum = Some((r + rx, t + tx));
            }
        }
        sum
    }

    fn programs(&mut self, span: Option<f32>) -> Vec<Program> {
        let mut groups: HashMap<String, Program> = HashMap::new();
        let mut times = HashMap::new();
        for dir in fs::read_dir(self.root.join("proc")).into_iter().flatten().flatten() {
            let Some(pid) = dir.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
            let path = dir.path();
            let Ok(stat) = fs::read_to_string(path.join("stat")) else { continue };
            // The name goes in parentheses and may have anything inside.
            let (Some(open), Some(close)) = (stat.find('('), stat.rfind(')')) else { continue };
            let f: Vec<&str> = stat[close + 1..].split_whitespace().collect();
            let get = |i: usize| f.get(i).and_then(|n| n.parse::<u64>().ok()).unwrap_or(0);
            let (ticks, pages) = (get(11) + get(12), get(21));
            // Threads of the kernel use no memory and only add noise.
            if pages == 0 {
                continue;
            }
            times.insert(pid, ticks);
            // The file of the program says more than the name of each process, such
            // as "Isolated Web Co" for Firefox. Of other users it cannot be read.
            let file = fs::read_link(path.join("exe")).ok().and_then(|p| Some(p.file_name()?.to_string_lossy().trim_end_matches(" (deleted)").to_owned()));
            let name = file.unwrap_or_else(|| stat[open + 1..close].to_owned());
            let p = groups.entry(name.clone()).or_insert_with(|| Program { name, ..Program::default() });
            // What it shares with others is not counted.
            let shared = fs::read_to_string(path.join("statm")).ok().and_then(|s| s.split_whitespace().nth(2)?.parse::<u64>().ok()).unwrap_or(0);
            p.memory += pages.saturating_sub(shared) * page_size();
            if let (Some(s), Some(t0)) = (span, self.programs.get(&pid)) {
                // Linux counts in hundredths of a second.
                p.cpu += ticks.saturating_sub(*t0) as f32 / s;
            }
        }
        self.programs = times;
        groups.into_values().collect()
    }

    fn graphics(&mut self) -> Graphics {
        if let Some(n) = &self.nvidia && let Ok(d) = n.device_by_index(0) {
            let memory = d.memory_info().ok();
            return Graphics {
                name: d.name().unwrap_or_default(),
                driver: n.sys_driver_version().map(|v| format!("NVIDIA {v}")).unwrap_or_default(),
                mhz: d.clock_info(Clock::Graphics).ok().map(u64::from),
                max_mhz: d.max_clock_info(Clock::Graphics).ok().map(u64::from),
                memory_used: memory.as_ref().map(|m| m.used),
                memory_total: memory.as_ref().map(|m| m.total),
                fan_percent: d.fan_speed(0).ok(),
                watts_limit: d.enforced_power_limit().ok().map(|mw| mw as f32 / 1000.0),
            };
        }
        let Some(card) = children(&self.root.join("sys/class/drm")).into_iter().find(|c| c.join("device/vendor").is_file() && c.file_name().is_some_and(|n| !n.to_string_lossy().contains('-') && n.to_string_lossy().starts_with("card"))) else {
            return Graphics::default();
        };
        let name = self.gpu_name.get_or_insert_with(|| {
            let id = |f: &str| text(&card.join("device").join(f)).map(|t| t.trim_start_matches("0x").to_owned()).unwrap_or_default();
            let known = fs::read_to_string(self.root.join("usr/share/hwdata/pci.ids")).unwrap_or_default();
            pci_name(&known, &id("vendor"), &id("device")).unwrap_or_default()
        });
        let amd_clock = || text(&card.join("device/pp_dpm_sclk"));
        let mhz = |line: &str| line.split_whitespace().nth(1)?.trim_end_matches("Mhz").parse::<u64>().ok();
        Graphics {
            name: name.clone(),
            driver: fs::read_link(card.join("device/driver")).ok().and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned())).unwrap_or_default(),
            mhz: integer(&card.join("gt_act_freq_mhz")).filter(|m| *m > 0).or_else(|| integer(&card.join("gt_cur_freq_mhz"))).or_else(|| amd_clock()?.lines().find(|l| l.ends_with('*')).and_then(mhz)),
            max_mhz: integer(&card.join("gt_max_freq_mhz")).or_else(|| amd_clock()?.lines().last().and_then(mhz)),
            memory_used: integer(&card.join("device/mem_info_vram_used")),
            memory_total: integer(&card.join("device/mem_info_vram_total")),
            ..Graphics::default()
        }
    }
}

impl Default for Inspector {
    fn default() -> Self {
        Self::new()
    }
}

struct Mount {
    device: String,
    place: String,
    kind: String,
    read_only: bool,
}

/// From `/proc/self/mounts`, the disks.
fn mounts(text: &str) -> Vec<Mount> {
    let mut all: Vec<Mount> = Vec::new();
    for line in text.lines() {
        let mut f = line.split(' ');
        let (Some(device), Some(place), Some(kind), Some(how)) = (f.next(), f.next(), f.next(), f.next()) else { continue };
        // Btrfs mounts the same disk many times. Once is enough.
        if !device.starts_with("/dev/") || device.starts_with("/dev/loop") || kind == "squashfs" || all.iter().any(|m| m.device == device) {
            continue;
        }
        all.push(Mount { device: device.to_owned(), place: place.replace("\\040", " "), kind: kind.to_owned(), read_only: how.split(',').any(|o| o == "ro") });
    }
    all
}

/// The room left in a disk, in bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Space {
    pub place: String,
    pub free: u64,
    pub total: u64,
}

/// That of the disks that stay in the computer: a full USB stick is nobody's problem.
pub fn spaces() -> Vec<Space> {
    let stays = |m: &Mount| !m.read_only && !["/run/media/", "/media/"].iter().any(|d| m.place.starts_with(d));
    let room = |m: Mount| {
        let s = rustix::fs::statvfs(&m.place).ok()?;
        // What is set aside for root is of no use to the rest.
        Some(Space { place: m.place, free: s.f_bavail * s.f_frsize, total: s.f_blocks * s.f_frsize })
    };
    let all = mounts(&fs::read_to_string("/proc/self/mounts").unwrap_or_default());
    all.into_iter().filter(stays).filter_map(room).filter(|s| s.total > 0).collect()
}

fn page_size() -> u64 {
    rustix::param::page_size() as u64
}

/// `label` and value of each sensor of that kind: `temp1_label`, `temp1_input`.
fn labelled(sensor: &Path, kind: &str) -> Vec<(String, u64)> {
    children(sensor)
        .into_iter()
        .filter_map(|f| {
            let base = f.file_name()?.to_str()?.strip_suffix("_label").filter(|n| n.starts_with(kind))?.to_owned();
            Some((text(&f)?, integer(&sensor.join(format!("{base}_input")))?))
        })
        .collect()
}

/// Without the marks and spaces that manufacturers add.
fn tidy(name: &str) -> String {
    let name = name.replace("(R)", "").replace("(TM)", "").replace("(tm)", "").replace(" CPU", "");
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `pci.ids` lists each maker at the start of the line and its devices after a tab.
fn pci_name(ids: &str, vendor: &str, device: &str) -> Option<String> {
    let mut lines = ids.lines().skip_while(|l| !l.starts_with(vendor) || vendor.is_empty());
    let maker = lines.next()?.split_once("  ")?.1;
    let model = lines.take_while(|l| l.starts_with('\t') || l.starts_with('#')).find_map(|l| l.strip_prefix('\t')?.strip_prefix(device)?.strip_prefix("  "))?;
    // "Navi 31 [Radeon RX 7900]": what is between brackets is the name people know.
    let model = model.split_once('[').and_then(|(_, m)| m.split_once(']')).map_or(model, |(m, _)| m);
    let maker = maker.split_whitespace().next()?;
    Some(if maker == "Advanced" { format!("AMD {model}") } else { format!("{maker} {model}") })
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::Path,
        time::{Duration, Instant},
    };

    use super::{Inspector, mounts, pci_name, tidy};

    fn put(root: &Path, path: &str, text: &str) {
        let r = root.join(path);
        fs::create_dir_all(r.parent().unwrap()).unwrap();
        fs::write(r, text).unwrap();
    }

    #[test]
    fn a_laptop() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        put(r, "proc/cpuinfo", "processor : 0\nmodel name\t: Intel(R) Core(TM) i7-4770HQ CPU @ 2.20GHz\n");
        put(r, "proc/loadavg", "0.50 0.40 0.30 2/812 4242\n");
        put(r, "proc/stat", "cpu  0 0 0 0\ncpu0 100 0 0 100 0 0 0 0\ncpu1 0 0 0 200 0 0 0 0\nintr 5\n");
        put(r, "sys/devices/system/cpu/cpu0/topology/core_id", "0\n");
        put(r, "sys/devices/system/cpu/cpu1/topology/core_id", "0\n");
        put(r, "sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq", "2200000\n");
        put(r, "sys/class/hwmon/hwmon1/name", "coretemp\n");
        put(r, "sys/class/hwmon/hwmon1/temp2_label", "Core 0\n");
        put(r, "sys/class/hwmon/hwmon1/temp2_input", "61000\n");
        put(r, "sys/class/hwmon/hwmon2/name", "applesmc\n");
        put(r, "sys/class/hwmon/hwmon2/fan1_label", "Left side \n");
        put(r, "sys/class/hwmon/hwmon2/fan1_input", "2160\n");
        put(r, "sys/class/hwmon/hwmon2/fan1_max", "6156\n");
        put(r, "sys/class/hwmon/hwmon2/fan2_input", "0\n");
        put(r, "proc/meminfo", "MemTotal: 1000 kB\nMemFree: 200 kB\nMemAvailable: 600 kB\nSwapTotal: 500 kB\nSwapFree: 450 kB\n");
        put(r, "proc/swaps", "Filename Type Size\n/dev/zram0 partition 500\n");
        put(r, "proc/diskstats", " 8 0 sda 1 0 100 0 1 0 200 0 0 0 0\n 8 1 sda1 1 0 100 0 1 0 200 0 0 0 0\n");
        fs::create_dir_all(r.join("sys/block/sda/device")).unwrap();
        put(r, "proc/77/stat", "77 (a (odd) name) S 1 1 1 0 -1 0 0 0 0 0 100 50 0 0 20 0 1 0 5 9999 300\n");
        put(r, "proc/77/statm", "900 300 100 0 0 0 0\n");
        put(r, "proc/2/stat", "2 (kthreadd) S 0 0 0 0 -1 0 0 0 0 0 9 9 0 0 20 0 1 0 5 0 0\n");

        let mut i = Inspector::at(r, None);
        let t0 = Instant::now();
        let a = i.look_at(t0);
        assert_eq!(a.cpu, "Intel Core i7-4770HQ @ 2.20GHz");
        assert_eq!((a.load.len(), a.threads), (3, Some(812)));
        assert_eq!((a.cores[0].usage, a.cores[0].mhz, a.cores[1].temp), (None, Some(2200), Some(61.0)));
        assert_eq!(a.fans, [("Left side".to_owned(), 2160, Some(6156))]);
        let m = &a.memory;
        assert_eq!((m.programs, m.cache, m.free, m.swap_used, m.zram), (400 * 1024, 400 * 1024, 200 * 1024, 50 * 1024, true));
        assert_eq!(a.by_memory.len(), 1);
        assert_eq!((a.by_memory[0].name.as_str(), a.by_memory[0].memory), ("a (odd) name", 200 * super::page_size()));

        put(r, "proc/stat", "cpu  0 0 0 0\ncpu0 175 0 0 125 0 0 0 0\ncpu1 0 0 0 300 0 0 0 0\n");
        put(r, "proc/diskstats", " 8 0 sda 1 0 300 0 1 0 200 0 0 0 0\n 8 1 sda1 1 0 300 0 1 0 200 0 0 0 0\n");
        put(r, "proc/77/stat", "77 (a (odd) name) S 1 1 1 0 -1 0 0 0 0 0 200 50 0 0 20 0 1 0 5 9999 300\n");
        let b = i.look_at(t0 + Duration::from_secs(2));
        assert_eq!((b.cores[0].usage, b.cores[1].usage), (Some(75.0), Some(0.0)));
        assert_eq!((b.disk_read, b.disk_write), (Some(51200.0), Some(0.0)));
        assert!((b.by_cpu[0].cpu - 50.0).abs() < 0.1);
    }

    #[test]
    fn nothing_to_read() {
        let d = tempfile::tempdir().unwrap();
        let a = Inspector::at(d.path(), None).look();
        assert!(a.cores.is_empty() && a.disks.is_empty() && a.by_cpu.is_empty());
    }

    #[test]
    fn disks_once() {
        let all = mounts("/dev/mapper/root / btrfs rw,noatime,subvol=/@ 0 0\n/dev/mapper/root /home btrfs rw 0 0\ntmpfs /tmp tmpfs rw 0 0\n/dev/sda1 /mnt/my\\040disk ext4 ro,relatime 0 0\n/dev/loop3 /snap squashfs ro 0 0\n");
        let all: Vec<_> = all.iter().map(|m| (m.place.as_str(), m.read_only)).collect();
        assert_eq!(all, [("/", false), ("/mnt/my disk", true)]);
    }

    #[test]
    fn names() {
        let ids = "1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t744c  Navi 31 [Radeon RX 7900 XTX]\n8086  Intel Corporation\n\t0d26  Crystal Well Integrated Graphics Controller\n\t\t106b 0147  MacBook\n";
        assert_eq!(pci_name(ids, "1002", "744c").as_deref(), Some("AMD Radeon RX 7900 XTX"));
        assert_eq!(pci_name(ids, "8086", "0d26").as_deref(), Some("Intel Crystal Well Integrated Graphics Controller"));
        assert_eq!(pci_name(ids, "8086", "ffff"), None);
        assert_eq!(tidy(" APPLE  SSD SM0256G "), "APPLE SSD SM0256G");
    }
}

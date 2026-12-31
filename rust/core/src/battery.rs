//! Everything the battery tells about itself.

use std::path::Path;

use crate::system::{children, integer, text};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Charging,
    Discharging,
    Full,
    /// Plugged in and holding its charge.
    Idle,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Battery {
    pub percent: u8,
    pub state: State,
    /// Minutes until it is empty or full.
    pub minutes: Option<u32>,
    pub watts: Option<f32>,
    pub volts: Option<f32>,
    pub amps: Option<f32>,
    pub temp: Option<f32>,
    /// What it holds now, what it holds when full and what it held when new.
    pub now: Option<f32>,
    pub full: Option<f32>,
    pub design: Option<f32>,
    /// `Wh` or `Ah`, for the three figures above.
    pub unit: &'static str,
    pub cycles: Option<u64>,
    pub maker: String,
    pub model: String,
    pub serial: String,
    pub technology: String,
    /// The percentage at which it stops charging, if one was set.
    pub limit: Option<u64>,
}

impl Battery {
    /// How much of its original capacity is left, from 0 to 1.
    pub fn health(&self) -> Option<f32> {
        let (full, design) = (self.full?, self.design?);
        (design > 0.0).then_some(full / design)
    }
}

pub fn read() -> Option<Battery> {
    read_at(Path::new("/"))
}

fn read_at(root: &Path) -> Option<Battery> {
    let supplies = children(&root.join("sys/class/power_supply"));
    // Mice and headsets have batteries too, but not the computer's.
    let dir = supplies.into_iter().find(|d| text(&d.join("type")).as_deref() == Some("Battery") && text(&d.join("scope")).as_deref() != Some("Device"))?;
    let word = |f: &str| text(&dir.join(f)).filter(|t| !t.is_empty() && !t.eq_ignore_ascii_case("unknown")).unwrap_or_default();
    // Some report a negative current while discharging.
    let micro = |f: &str| text(&dir.join(f))?.parse::<i64>().ok().map(|n| n.unsigned_abs() as f32 / 1e6);
    let state = match word("status").as_str() {
        "Charging" => State::Charging,
        "Discharging" => State::Discharging,
        "Full" => State::Full,
        _ => State::Idle,
    };
    let (kind, unit) = if dir.join("energy_full").exists() { ("energy", "Wh") } else { ("charge", "Ah") };
    let amount = |what: &str| micro(&format!("{kind}_{what}")).filter(|v| *v > 0.0);
    let (now, full) = (amount("now"), amount("full"));
    let (volts, amps) = (micro("voltage_now").filter(|v| *v > 0.0), micro("current_now"));
    let watts = micro("power_now").or_else(|| Some(volts? * amps?));
    let rate = if unit == "Wh" { watts } else { amps };
    let hours = match (state, now, full, rate.filter(|r| *r > 0.01)) {
        (State::Discharging, Some(n), _, Some(r)) => Some(n / r),
        (State::Charging, Some(n), Some(f), Some(r)) => Some((f - n).max(0.0) / r),
        _ => None,
    };
    let temp = text(&dir.join("temp")).and_then(|t| t.parse::<f32>().ok()).map(|t| t / 10.0).or_else(|| apple_temp(root));
    Some(Battery {
        percent: integer(&dir.join("capacity"))?.min(100) as u8,
        state,
        // Right after plugging it in the rate is near zero, and the time absurd.
        minutes: hours.map(|h| (h * 60.0) as u32).filter(|m| *m < 48 * 60),
        watts: watts.filter(|w| *w > 0.0),
        volts,
        amps: amps.filter(|a| *a > 0.0),
        temp: temp.filter(|t| *t > 0.0),
        now,
        full,
        design: amount("full_design"),
        unit,
        cycles: integer(&dir.join("cycle_count")).filter(|c| *c > 0),
        maker: word("manufacturer"),
        model: word("model_name"),
        serial: word("serial_number"),
        technology: word("technology"),
        limit: integer(&dir.join("charge_control_end_threshold")).filter(|l| (1..100).contains(l)),
    })
}

/// Macs give it apart, among the sensors of the board: TB0T is the battery.
fn apple_temp(root: &Path) -> Option<f32> {
    let board = children(&root.join("sys/class/hwmon")).into_iter().find(|s| text(&s.join("name")).as_deref() == Some("applesmc"))?;
    // Its files may be next to the name or in the device.
    [board.clone(), board.join("device")].iter().find_map(|dir| {
        children(dir).into_iter().find_map(|f| {
            let base = f.file_name()?.to_str()?.strip_suffix("_label")?.to_owned();
            (text(&f)? == "TB0T").then(|| integer(&dir.join(format!("{base}_input"))).map(|t| t as f32 / 1000.0))?
        })
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{State, read_at};

    fn battery(files: &[(&str, &str)]) -> Option<super::Battery> {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("sys/class/power_supply/BAT0");
        fs::create_dir_all(&dir).unwrap();
        for (name, text) in files {
            fs::write(dir.join(name), text).unwrap();
        }
        let board = d.path().join("sys/class/hwmon/hwmon4");
        fs::create_dir_all(&board).unwrap();
        for (name, text) in [("name", "applesmc\n"), ("temp1_label", "TB0T\n"), ("temp1_input", "31500\n")] {
            fs::write(board.join(name), text).unwrap();
        }
        read_at(d.path())
    }

    #[test]
    fn a_macbook_measures_the_charge() {
        let b = battery(&[
            ("type", "Battery\n"), ("status", "Discharging\n"), ("capacity", "50\n"), ("charge_now", "4000000\n"), ("charge_full", "8000000\n"),
            ("charge_full_design", "8755000\n"), ("current_now", "-2000000\n"), ("voltage_now", "11400000\n"), ("cycle_count", "312\n"), ("serial_number", "Unknown\n"),
        ])
        .unwrap();
        assert_eq!((b.state, b.minutes, b.unit, b.cycles), (State::Discharging, Some(120), "Ah", Some(312)));
        assert!((b.watts.unwrap() - 22.8).abs() < 0.01 && (b.health().unwrap() - 0.9138).abs() < 0.001);
        assert_eq!((b.temp, b.serial.as_str()), (Some(31.5), ""));
    }

    #[test]
    fn others_measure_the_energy() {
        let b = battery(&[("type", "Battery\n"), ("status", "Charging\n"), ("capacity", "80\n"), ("energy_now", "40000000\n"), ("energy_full", "50000000\n"), ("power_now", "20000000\n"), ("temp", "305\n")]).unwrap();
        assert_eq!((b.minutes, b.unit, b.temp, b.health()), (Some(30), "Wh", Some(30.5), None));
    }

    #[test]
    fn a_mouse_is_not_the_computer() {
        assert!(battery(&[("type", "Battery\n"), ("scope", "Device\n"), ("capacity", "80\n")]).is_none());
    }
}

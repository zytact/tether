use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::LazyLock;

use anyhow::{Context, bail};
use chrono::{DateTime, Local};
use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq)]
pub struct BatteryReading {
    pub percent: f64,
    pub charging: bool,
    pub health: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BatteryCheck {
    pub checked_at: DateTime<Local>,
    pub result: Result<BatteryReading, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct WholePercent(u8);

impl WholePercent {
    pub fn rounded(value: f64) -> Self {
        Self(value.round().clamp(0.0, 100.0) as u8)
    }

    pub const fn get(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for WholePercent {
    type Error = String;

    fn try_from(value: u8) -> Result<Self, String> {
        match value {
            0..=100 => Ok(Self(value)),
            _ => Err(format!("{value} is over 100 percent")),
        }
    }
}

impl From<WholePercent> for u8 {
    fn from(percent: WholePercent) -> Self {
        percent.0
    }
}

pub fn battery_health(check: Option<&BatteryCheck>) -> Option<WholePercent> {
    let reading = check?.result.as_ref().ok()?;
    reading.health.map(WholePercent::rounded)
}

pub fn battery_label(check: Option<&BatteryCheck>) -> String {
    match check.map(|check| &check.result) {
        None => "Checking the battery".into(),
        Some(Err(_)) => "Battery unavailable".into(),
        Some(Ok(reading)) => {
            let state = if reading.charging { "Charging" } else { "Not charging" };
            format!("{}% · {state}", reading.percent.round())
        }
    }
}

pub fn health_label(check: Option<&BatteryCheck>) -> String {
    match (check, battery_health(check)) {
        (_, Some(health)) => format!("{}% health", health.get()),
        (None, None) => "Checking health".into(),
        (Some(_), None) => "Health unavailable".into(),
    }
}

pub fn read_battery(power_supply: &Path) -> anyhow::Result<BatteryReading> {
    if cfg!(target_os = "macos") {
        read_macos_battery()
    } else if cfg!(windows) {
        parse_windows_battery(&run(
            "powershell.exe",
            &["-NoProfile", "-NonInteractive", "-Command", WINDOWS_QUERY],
        )?)
    } else {
        read_linux_battery(power_supply)
    }
}

fn run(program: &str, arguments: &[&str]) -> anyhow::Result<String> {
    let mut command = Command::new(program);
    command.args(arguments);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command.output().with_context(|| format!("could not run {program}"))?;
    if !output.status.success() {
        bail!("{program} failed: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn read_linux_battery(root: &Path) -> anyhow::Result<BatteryReading> {
    let mut supplies = fs::read_dir(root)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()?;
    supplies.sort();
    for supply in supplies {
        let read = |file: &str| {
            fs::read_to_string(supply.join(file))
                .ok()
                .map(|text| text.trim().to_owned())
        };
        if read("type").as_deref() != Some("Battery") || read("scope").as_deref() == Some("Device") {
            continue;
        }
        let number = |file: &str| read(file)?.parse::<f64>().ok();
        let health = |full: &str, design: &str| percent_of(number(full)?, number(design)?);
        return Ok(BatteryReading {
            health: health("energy_full", "energy_full_design").or_else(|| health("charge_full", "charge_full_design")),
            ..parse_linux_battery(read("capacity").as_deref(), read("status").as_deref())?
        });
    }
    bail!("No battery found.")
}

fn parse_linux_battery(capacity: Option<&str>, status: Option<&str>) -> anyhow::Result<BatteryReading> {
    let percent = capacity
        .and_then(|capacity| capacity.parse::<f64>().ok())
        .filter(|percent| percent.is_finite())
        .context("The battery reports no charge.")?;
    Ok(BatteryReading {
        percent,
        charging: status == Some("Charging"),
        health: None,
    })
}

fn read_macos_battery() -> anyhow::Result<BatteryReading> {
    let reading = parse_pmset(&run("pmset", &["-g", "batt"])?)?;
    let health = run("ioreg", &["-rn", "AppleSmartBattery"])
        .ok()
        .and_then(|output| parse_ioreg_health(&output));
    Ok(BatteryReading { health, ..reading })
}

fn parse_pmset(output: &str) -> anyhow::Result<BatteryReading> {
    static BATTERY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"InternalBattery.*?\t(\d+)%; ([^;]+);").expect("valid pattern"));
    let (_, [percent, state]) = BATTERY.captures(output).context("No battery found.")?.extract();
    Ok(BatteryReading {
        percent: percent.parse()?,
        charging: matches!(state, "charging" | "finishing charge"),
        health: None,
    })
}

fn parse_ioreg_health(output: &str) -> Option<f64> {
    let value = |key: &str| {
        let (_, rest) = output.split_once(&format!("\"{key}\" = "))?;
        rest.lines().next()?.trim().parse::<f64>().ok()
    };
    percent_of(value("AppleRawMaxCapacity")?, value("DesignCapacity")?)
}

const WINDOWS_QUERY: &str = "\
$status = Get-CimInstance -Namespace root/wmi -ClassName BatteryStatus | Select-Object -First 1; \
$full = Get-CimInstance -Namespace root/wmi -ClassName BatteryFullChargedCapacity | Select-Object -First 1; \
$static = Get-CimInstance -Namespace root/wmi -ClassName BatteryStaticData -ErrorAction SilentlyContinue | Select-Object -First 1; \
if ($status) { @{ remaining = $status.RemainingCapacity; full = $full.FullChargedCapacity; design = $static.DesignedCapacity; charging = $status.Charging } | ConvertTo-Json -Compress }";

#[derive(Deserialize)]
struct WindowsBattery {
    remaining: Option<f64>,
    full: Option<f64>,
    design: Option<f64>,
    charging: Option<bool>,
}

fn parse_windows_battery(output: &str) -> anyhow::Result<BatteryReading> {
    if output.trim().is_empty() {
        bail!("No battery found.");
    }
    let battery: WindowsBattery = serde_json::from_str(output)?;
    let (Some(remaining), Some(full)) = (battery.remaining, battery.full.filter(|full| *full > 0.0)) else {
        bail!("The battery reports no charge.");
    };
    Ok(BatteryReading {
        percent: remaining / full * 100.0,
        charging: battery.charging == Some(true),
        health: battery.design.and_then(|design| percent_of(full, design)),
    })
}

fn percent_of(part: f64, whole: f64) -> Option<f64> {
    (part > 0.0 && whole > 0.0).then_some(part / whole * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(health: Option<f64>) -> BatteryCheck {
        BatteryCheck {
            checked_at: Local::now(),
            result: Ok(BatteryReading {
                percent: 84.6,
                charging: true,
                health,
            }),
        }
    }

    fn failed() -> BatteryCheck {
        BatteryCheck {
            checked_at: Local::now(),
            result: Err("No battery found.".into()),
        }
    }

    fn supply(root: &Path, name: &str, files: &[(&str, &str)]) {
        let directory = root.join(name);
        fs::create_dir(&directory).unwrap();
        for (file, value) in files {
            fs::write(directory.join(file), format!("{value}\n")).unwrap();
        }
    }

    #[test]
    fn labels_the_charge_and_health() {
        let reading = check(Some(91.2));
        assert_eq!(battery_label(None), "Checking the battery");
        assert_eq!(battery_label(Some(&reading)), "85% · Charging");
        assert_eq!(battery_label(Some(&failed())), "Battery unavailable");
        assert_eq!(health_label(None), "Checking health");
        assert_eq!(health_label(Some(&reading)), "91% health");
        assert_eq!(health_label(Some(&check(None))), "Health unavailable");
        assert_eq!(health_label(Some(&failed())), "Health unavailable");
    }

    #[test]
    fn rounds_the_health_and_counts_more_than_the_design_capacity_as_100() {
        let rounded = [84.5, 100.4, 103.0].map(|health| battery_health(Some(&check(Some(health)))).unwrap().get());
        assert_eq!(rounded, [85, 100, 100]);
    }

    #[test]
    fn linux_skips_peripherals_and_reads_health_from_either_unit() {
        let root = tempfile::tempdir().unwrap();
        supply(root.path(), "AC", &[("type", "Mains")]);
        supply(
            root.path(),
            "0-mouse",
            &[
                ("type", "Battery"),
                ("scope", "Device"),
                ("capacity", "5"),
                ("status", "Discharging"),
            ],
        );
        assert_eq!(
            read_linux_battery(root.path()).unwrap_err().to_string(),
            "No battery found."
        );
        supply(
            root.path(),
            "BAT0",
            &[
                ("type", "Battery"),
                ("capacity", "85"),
                ("status", "Charging"),
                ("charge_full", "4000"),
                ("charge_full_design", "5000"),
            ],
        );
        assert_eq!(
            read_linux_battery(root.path()).unwrap(),
            BatteryReading {
                percent: 85.0,
                charging: true,
                health: Some(80.0),
            }
        );
    }

    #[test]
    fn linux_counts_only_a_charging_status_as_charging() {
        assert!(parse_linux_battery(Some("85"), Some("Charging")).unwrap().charging);
        assert!(!parse_linux_battery(Some("100"), Some("Full")).unwrap().charging);
        assert!(!parse_linux_battery(Some("80"), Some("Not charging")).unwrap().charging);
        for capacity in [None, Some(""), Some("unknown"), Some("nan")] {
            assert!(parse_linux_battery(capacity, Some("Charging")).is_err());
        }
    }

    #[test]
    fn macos_reads_the_internal_battery() {
        let charging = |state: &str| {
            let output = format!(
                "Now drawing from 'AC Power'\n -InternalBattery-0 (id=4653155)\t86%; {state}; 0:41 remaining present: true\n"
            );
            let reading = parse_pmset(&output).unwrap();
            assert_eq!(reading.percent, 86.0);
            reading.charging
        };
        assert!(charging("charging"));
        assert!(charging("finishing charge"));
        assert!(!charging("discharging"));
        assert!(!charging("charged"));
        assert!(parse_pmset("Now drawing from 'AC Power'\n").is_err());
    }

    #[test]
    fn macos_compares_the_raw_full_charge_with_the_design_capacity() {
        let output = "  \"MaxCapacity\" = 92\n  \"AppleRawMaxCapacity\" = 4400\n  \"DesignCapacity\" = 5000\n";
        assert_eq!(parse_ioreg_health(output), Some(88.0));
        let nested = "  | |   \"AppleRawMaxCapacity\" = 4400\n  | |   \"DesignCapacity\" = 5000\n";
        assert_eq!(parse_ioreg_health(nested), Some(88.0));
        assert_eq!(parse_ioreg_health("  \"MaxCapacity\" = 92\n"), None);
    }

    #[test]
    fn windows_reads_the_driver_status() {
        let reading =
            parse_windows_battery(r#"{"remaining":9500,"full":50000,"design":62500,"charging":false}"#).unwrap();
        assert_eq!(
            reading,
            BatteryReading {
                percent: 19.0,
                charging: false,
                health: Some(80.0),
            }
        );
        let without_design =
            parse_windows_battery(r#"{"remaining":1,"full":2,"design":null,"charging":true}"#).unwrap();
        assert!(without_design.charging);
        assert_eq!(without_design.health, None);
        assert!(parse_windows_battery("\r\n").is_err());
        assert!(parse_windows_battery(r#"{"remaining":1,"full":0}"#).is_err());
    }
}

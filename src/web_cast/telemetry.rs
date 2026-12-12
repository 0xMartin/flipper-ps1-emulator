//! Real Linux system measurements; missing preview values remain visibly unavailable.

use std::fs;
use std::path::Path;

/// Last CPU counters used to compute interval utilization.
#[derive(Default)]
pub struct Telemetry {
    previous: Option<(u64, u64)>,
}

impl Telemetry {
    /// Samples system CPU and battery sysfs data; called on the cast worker.
    pub fn sample(&mut self) -> String {
        let cpu = fs::read_to_string("/proc/stat").ok().and_then(|text| {
            let values: Vec<u64> = text
                .lines()
                .next()?
                .split_whitespace()
                .skip(1)
                .take(8)
                .map(str::parse)
                .collect::<Result<_, _>>()
                .ok()?;
            if values.len() < 5 {
                return None;
            }
            let total = values.iter().sum::<u64>();
            let idle = values[3] + values[4];
            let previous = self.previous.replace((total, idle))?;
            let delta = total.checked_sub(previous.0)?;
            let idle_delta = idle.checked_sub(previous.1)?;
            (delta > 0).then(|| 100.0 * (delta.saturating_sub(idle_delta)) as f64 / delta as f64)
        });
        let mut battery = None;
        let mut watts = None;
        if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
            for entry in entries.flatten() {
                let path = entry.path();
                if fs::read_to_string(path.join("type"))
                    .ok()
                    .as_deref()
                    .map(str::trim)
                    != Some("Battery")
                {
                    continue;
                }
                battery = read(&path, "capacity").filter(|value| (0.0..=100.0).contains(value));
                watts = read(&path, "power_now")
                    .map(|value| value.abs() / 1_000_000.0)
                    .or_else(|| {
                        Some(read(&path, "current_now")?.abs() * read(&path, "voltage_now")? / 1e12)
                    });
                break;
            }
        }
        format_values(cpu, battery, watts)
    }
}

fn read(path: &Path, name: &str) -> Option<f64> {
    fs::read_to_string(path.join(name))
        .ok()?
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

/// Formats optional measurements without presenting fabricated fallback numbers.
pub fn format_values(cpu: Option<f64>, battery: Option<f64>, watts: Option<f64>) -> String {
    let value = |number: Option<f64>, unit: &str| {
        number
            .filter(|v| v.is_finite())
            .map_or_else(|| "N/A".into(), |v| format!("{v:.0}{unit}"))
    };
    format!(
        "CPU {}  Bat {}  {}",
        value(cpu, "%"),
        value(battery, "%"),
        watts
            .filter(|v| v.is_finite())
            .map_or_else(|| "N/A W".into(), |v| format!("{v:.1} W"))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fallback_and_measured_values_are_distinguishable() {
        assert_eq!(format_values(None, None, None), "CPU N/A  Bat N/A  N/A W");
        assert_eq!(
            format_values(Some(23.4), Some(77.0), Some(2.46)),
            "CPU 23%  Bat 77%  2.5 W"
        );
        assert_eq!(
            format_values(Some(f64::NAN), None, None),
            "CPU N/A  Bat N/A  N/A W"
        );
    }
}

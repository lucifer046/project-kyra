use kayra_policy::ActionResult;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

pub fn battery() -> ActionResult {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: fills a struct we own.
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
        return ActionResult::failed("I couldn't read the battery.");
    }
    if status.BatteryFlag & 128 != 0 || status.BatteryLifePercent == 255 {
        return ActionResult::ok("This computer has no battery; it's running on mains power.");
    }
    let pct = status.BatteryLifePercent;
    let plugged = status.ACLineStatus == 1;
    let mut text = format!("Battery is at {pct} percent");
    if plugged {
        text.push_str(if pct >= 100 {
            " and fully charged."
        } else {
            " and charging."
        });
    } else {
        let secs = status.BatteryLifeTime;
        if secs != u32::MAX && secs > 0 {
            let (h, m) = (secs / 3600, (secs % 3600) / 60);
            if h > 0 {
                text.push_str(&format!(", about {h} hours {m} minutes left."));
            } else {
                text.push_str(&format!(", about {m} minutes left."));
            }
        } else {
            text.push('.');
        }
    }
    ActionResult::ok(text)
}

/// (percent, charging) for routines' battery triggers; `None` without a battery.
pub fn battery_level() -> Option<(u8, bool)> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: fills a struct we own.
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    if status.BatteryFlag & 128 != 0 || status.BatteryLifePercent > 100 {
        return None;
    }
    Some((status.BatteryLifePercent, status.ACLineStatus == 1))
}

pub fn system() -> ActionResult {
    use sysinfo::System;
    let Ok(mut sys) = System::new() else {
        return ActionResult::failed("I couldn't read the system stats.");
    };
    sys.refresh_cpu_usage();
    std::thread::sleep(
        sysinfo::MINIMUM_CPU_UPDATE_INTERVAL.max(std::time::Duration::from_millis(200)),
    );
    sys.refresh_cpu_usage();
    sys.refresh_memory();
    let cpu = sys.global_cpu_usage().round() as u32;
    let gib = |b: u64| b as f64 / 1_073_741_824.0;
    let used = gib(sys.used_memory());
    let total = gib(sys.total_memory());
    let up = System::uptime().unwrap_or(0);
    let (d, h, m) = (up / 86_400, (up % 86_400) / 3600, (up % 3600) / 60);
    let uptime = if d > 0 {
        format!("{d} days {h} hours")
    } else if h > 0 {
        format!("{h} hours {m} minutes")
    } else {
        format!("{m} minutes")
    };
    ActionResult::ok(format!(
        "CPU is at {cpu} percent. Memory: {used:.1} of {total:.1} gigabytes in use. Up for {uptime}."
    ))
}

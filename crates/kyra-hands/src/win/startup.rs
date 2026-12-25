//! Starting Kyra with Windows.
//!
//! * Installed from the MSIX package: the package's `windows.startupTask` ("KyraStartup",
//!   on by default). Windows shows it in Task Manager's Startup apps, where you can switch it
//!   off too; once you switch it off there, only you can switch it back on there.
//! * Portable or development builds: a value named "Kyra" under
//!   HKCU\Software\Microsoft\Windows\CurrentVersion\Run pointing at this kyra.exe, for your
//!   Windows account only. Nothing is written until you ask.

use super::util::wide;
use kyra_policy::ActionResult;
use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR};

const TASK_ID: &str = "KyraStartup";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "Kyra";

/// The package's startup task, when Kyra runs from its MSIX package.
fn task() -> Option<StartupTask> {
    StartupTask::GetAsync(&HSTRING::from(TASK_ID))
        .ok()?
        .join()
        .ok()
}

fn exe_command() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(format!("\"{}\" --background", exe.display()))
}

fn run_value() -> Option<String> {
    let key = wide(RUN_KEY);
    let name = wide(VALUE);
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: reads a string value into our buffer, whose size we pass.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let len = (size as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buf[..len.min(buf.len())]))
}

/// Kyra was called Kayra: a portable Kayra's Run value ("Kayra") becomes "Kyra", pointing at
/// this kyra.exe. Returns true when it moved one.
pub fn migrate_old_name() -> bool {
    if task().is_some() {
        return false;
    }
    let key = wide(RUN_KEY);
    let old = wide("Kayra");
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: reads a string value into our buffer, whose size we pass.
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(old.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    } == ERROR_SUCCESS;
    if !found {
        return false;
    }
    // SAFETY: deletes one value under the user's own Run key.
    let _ = unsafe {
        RegDeleteKeyValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(old.as_ptr()),
        )
    };
    set(true).is_ok()
}

/// True when Kyra starts with Windows.
pub fn enabled() -> bool {
    if let Some(t) = task() {
        return matches!(
            t.State(),
            Ok(StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy)
        );
    }
    run_value().is_some()
}

pub fn set(on: bool) -> ActionResult {
    if let Some(t) = task() {
        if on {
            return match t.RequestEnableAsync().and_then(|op| op.join()) {
                Ok(StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy) => {
                    ActionResult::ok("Kyra will start when you sign in to Windows.")
                }
                Ok(StartupTaskState::DisabledByUser) => ActionResult::blocked(
                    "You switched Kyra off in Task Manager's Startup apps, so only you can switch it back on there.",
                ),
                Ok(StartupTaskState::DisabledByPolicy) => {
                    ActionResult::blocked("Your organisation's settings don't allow that.")
                }
                _ => ActionResult::failed("Windows didn't switch it on."),
            };
        }
        let _ = t.Disable();
        return ActionResult::ok("Kyra won't start with Windows any more.");
    }
    let key = wide(RUN_KEY);
    let name = wide(VALUE);
    if on {
        let Some(command) = exe_command() else {
            return ActionResult::failed("I couldn't find kyra.exe.");
        };
        let data: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: writes one string value; data is a NUL-terminated UTF-16 buffer we own.
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(name.as_ptr()),
                REG_SZ.0,
                Some(data.as_ptr().cast()),
                (data.len() * 2) as u32,
            )
        };
        if status == ERROR_SUCCESS {
            ActionResult::ok("Kyra will start when you sign in to Windows.")
        } else {
            ActionResult::failed("Windows didn't let me add Kyra to the startup apps.")
        }
    } else {
        // SAFETY: deletes one value under the user's own Run key.
        let _ = unsafe {
            RegDeleteKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(name.as_ptr()),
            )
        };
        ActionResult::ok("Kyra won't start with Windows any more.")
    }
}

pub fn status() -> ActionResult {
    ActionResult::ok(if enabled() {
        "Yes, Kyra starts when you sign in to Windows."
    } else {
        "No, Kyra doesn't start with Windows. Say \"start with Windows\" to change that."
    })
}

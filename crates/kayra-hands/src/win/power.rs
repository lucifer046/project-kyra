//! Lock, shut down, restart, sign out and sleep. Shutdown and restart use a 20-second grace
//! period, so "undo" can still cancel them.

use crate::{Outcome, UndoOp};
use kayra_policy::ActionResult;
use windows::Win32::Foundation::{CloseHandle, HANDLE, LUID};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED,
    SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::{
    AbortSystemShutdownW, EWX_LOGOFF, ExitWindowsEx, InitiateShutdownW, LockWorkStation,
    SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_OTHER, SHTDN_REASON_MINOR_OTHER,
    SHUTDOWN_POWEROFF, SHUTDOWN_RESTART,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{PCWSTR, w};

const GRACE_SECONDS: u32 = 20;

fn enable_shutdown_privilege() -> windows::core::Result<()> {
    // SAFETY: adjusting this process's own token to enable SeShutdownPrivilege.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )?;
        let mut luid = LUID::default();
        let result =
            LookupPrivilegeValueW(PCWSTR::null(), SE_SHUTDOWN_NAME, &mut luid).and_then(|_| {
                let privileges = TOKEN_PRIVILEGES {
                    PrivilegeCount: 1,
                    Privileges: [LUID_AND_ATTRIBUTES {
                        Luid: luid,
                        Attributes: SE_PRIVILEGE_ENABLED,
                    }],
                };
                AdjustTokenPrivileges(token, false, Some(&privileges), 0, None, None)
            });
        let _ = CloseHandle(token);
        result
    }
}

pub fn lock() -> ActionResult {
    // SAFETY: no arguments; locks the interactive session.
    match unsafe { LockWorkStation() } {
        Ok(()) => ActionResult::ok("Locked."),
        Err(_) => ActionResult::failed("I couldn't lock the computer."),
    }
}

pub fn shutdown(restart: bool) -> Outcome {
    if let Err(e) = enable_shutdown_privilege() {
        tracing::warn!(error = %e, "shutdown privilege");
    }
    let flags = if restart {
        SHUTDOWN_RESTART
    } else {
        SHUTDOWN_POWEROFF
    };
    let reason = SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_MINOR_OTHER | SHTDN_REASON_FLAG_PLANNED;
    let message = if restart {
        w!("Kayra is restarting the computer.")
    } else {
        w!("Kayra is shutting down the computer.")
    };
    // SAFETY: local machine (null name), a static message, a grace period; returns a Win32 code.
    let code = unsafe { InitiateShutdownW(PCWSTR::null(), message, GRACE_SECONDS, flags, reason) };
    if code == 0 {
        let what = if restart {
            "Restarting"
        } else {
            "Shutting down"
        };
        Outcome::undoable(
            ActionResult::ok(format!(
                "{what} in {GRACE_SECONDS} seconds. Say undo to cancel."
            )),
            UndoOp::AbortShutdown,
        )
    } else {
        tracing::warn!(code, "InitiateShutdownW failed");
        ActionResult::failed("Windows didn't let me start the shutdown.").into()
    }
}

pub fn abort_shutdown() -> ActionResult {
    let _ = enable_shutdown_privilege();
    // SAFETY: aborts a pending shutdown on the local machine.
    match unsafe { AbortSystemShutdownW(PCWSTR::null()) } {
        Ok(()) => ActionResult::ok("Cancelled."),
        Err(_) => ActionResult::failed("It's too late to cancel that shutdown."),
    }
}

pub fn sign_out() -> ActionResult {
    let reason = SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_MINOR_OTHER | SHTDN_REASON_FLAG_PLANNED;
    // SAFETY: logs off the current interactive user; Windows asks apps to save first.
    match unsafe { ExitWindowsEx(EWX_LOGOFF, reason) } {
        Ok(()) => ActionResult::ok("Signing out."),
        Err(_) => ActionResult::failed("I couldn't sign you out."),
    }
}

pub fn sleep() -> ActionResult {
    let _ = enable_shutdown_privilege();
    // SAFETY: requests suspend (not hibernate), letting apps veto, keeping wake events.
    let ok = unsafe { SetSuspendState(false, false, false) };
    if ok {
        ActionResult::ok("Going to sleep.")
    } else {
        ActionResult::failed("Windows didn't let the computer sleep.")
    }
}

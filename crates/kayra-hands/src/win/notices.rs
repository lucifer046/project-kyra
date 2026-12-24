//! Windows notifications and whether someone is at the PC, for the notifications inbox and
//! proactive suggestions (`kayra-core/src/inbox.rs`, `proactive.rs`).
//!
//! Notifications: `UserNotificationListener` (WinRT). It needs package identity (the MSIX, or
//! the development identity), the `userNotificationListener` capability in the manifest, and
//! the user's yes: the first call asks Windows, which shows its own prompt; afterwards the
//! switch is in Settings > Privacy & security > Notifications. Kayra only reads; it never
//! dismisses a notification.
//!
//! Presence: seconds since the last key or mouse input (`GetLastInputInfo`), and whether
//! Windows itself says not to disturb (full-screen game or video, presentation mode, Focus,
//! the screen locked), from `SHQueryUserNotificationState`.

use crate::{Notice, Presence};
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::Shell::{
    QUNS_ACCEPTS_NOTIFICATIONS, QUNS_APP, SHQueryUserNotificationState,
};

/// 100-nanosecond intervals between 1601-01-01 and 1970-01-01.
const EPOCH_DIFF: i64 = 116_444_736_000_000_000;

pub(crate) fn notifications(ask: bool) -> Result<Vec<Notice>, String> {
    let listener = UserNotificationListener::Current().map_err(|_| {
        "Reading notifications needs the installed Kayra (or the development identity).".to_owned()
    })?;
    let mut status = listener
        .GetAccessStatus()
        .map_err(|e| format!("Windows didn't say whether I may read notifications ({e})."))?;
    if status == UserNotificationListenerAccessStatus::Unspecified && ask {
        status = listener
            .RequestAccessAsync()
            .and_then(|op| op.join())
            .unwrap_or(UserNotificationListenerAccessStatus::Denied);
    }
    if status != UserNotificationListenerAccessStatus::Allowed {
        return Err("I'm not allowed to read your notifications. Turn on notification access for Kayra in Settings > Privacy & security > Notifications.".into());
    }
    let list = listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .and_then(|op| op.join())
        .map_err(|e| format!("Windows didn't give me the notifications ({e})."))?;
    let generic = KnownNotificationBindings::ToastGeneric().map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for n in &list {
        let app = n
            .AppInfo()
            .and_then(|a| a.DisplayInfo())
            .and_then(|d| d.DisplayName())
            .map(|s| s.to_string())
            .unwrap_or_default();
        let texts: Vec<String> = n
            .Notification()
            .and_then(|x| x.Visual())
            .and_then(|v| v.GetBinding(&generic))
            .and_then(|b| b.GetTextElements())
            .map(|els| {
                els.into_iter()
                    .filter_map(|t| t.Text().ok().map(|s| s.to_string()))
                    .filter(|t| !t.trim().is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let at_unix = n
            .CreationTime()
            .map(|t| (t.UniversalTime - EPOCH_DIFF) / 10_000_000)
            .unwrap_or(0);
        let mut texts = texts.into_iter();
        out.push(Notice {
            id: n.Id().unwrap_or(0),
            app,
            title: texts.next().unwrap_or_default(),
            body: texts.collect::<Vec<_>>().join(" "),
            at_unix,
        });
    }
    out.sort_by_key(|n| std::cmp::Reverse(n.at_unix));
    Ok(out)
}

pub(crate) fn presence() -> Presence {
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `info` is a valid LASTINPUTINFO with its size set; both calls only read state.
    let idle_secs = unsafe { GetLastInputInfo(&mut info).as_bool() }
        .then(|| u64::from(unsafe { GetTickCount() }.wrapping_sub(info.dwTime)) / 1000);
    // SAFETY: no arguments beyond the out value the wrapper manages.
    let busy = unsafe { SHQueryUserNotificationState() }
        .ok()
        .map(|state| state != QUNS_ACCEPTS_NOTIFICATIONS && state != QUNS_APP);
    Presence { idle_secs, busy }
}

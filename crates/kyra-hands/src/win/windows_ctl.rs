//! Window management: snap, minimise, maximise, restore and close.
//!
//! "The current window" skips Kyra's own windows and, when Kyra was started from a
//! terminal, the terminal it is typing in, so a typed "snap left" moves the app you were
//! using rather than the console.

use super::util::from_wide;
use crate::{Outcome, UndoOp, WindowPlacement};
use kyra_policy::ActionResult;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::Console::GetConsoleWindow;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_HWNDNEXT, GW_OWNER, GWL_EXSTYLE, GetForegroundWindow, GetWindow,
    GetWindowLongW, GetWindowPlacement, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindow, IsWindowVisible, PostMessageW, SHOW_WINDOW_CMD, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE,
    SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow, SetWindowPlacement, SetWindowPos,
    ShowWindow, WINDOWPLACEMENT, WM_CLOSE, WS_EX_TOOLWINDOW,
};
use windows::core::BOOL;

/// A visible, top-level app window as Kyra sees it.
#[derive(Debug, Clone)]
pub struct AppWindow {
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    /// Lowercase image name, e.g. "notepad.exe".
    pub process: String,
    pub path: Option<String>,
}

pub fn hwnd_of(raw: isize) -> HWND {
    HWND(raw as *mut core::ffi::c_void)
}

pub fn process_path(pid: u32) -> Option<String> {
    // SAFETY: limited-information query of another process; the handle is always closed.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        ok.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

fn describe(hwnd: HWND) -> Option<AppWindow> {
    // SAFETY: read-only queries on a window handle from EnumWindows/GetForegroundWindow.
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return None;
        }
        if GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
            return None;
        }
        if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return None;
        }
        let mut buf = [0u16; 512];
        let len = GetWindowTextW(hwnd, &mut buf);
        let title = from_wide(&buf[..len.max(0) as usize]);
        if title.is_empty() || title == "Program Manager" {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let path = process_path(pid);
        let process = path
            .as_deref()
            .and_then(|p| p.rsplit('\\').next())
            .unwrap_or("")
            .to_lowercase();
        Some(AppWindow {
            hwnd: hwnd.0 as isize,
            pid,
            title,
            process,
            path,
        })
    }
}

/// All visible app windows, top of the z-order first.
pub fn app_windows() -> Vec<AppWindow> {
    unsafe extern "system" fn each(hwnd: HWND, data: LPARAM) -> BOOL {
        // SAFETY: data is the &mut Vec passed below, alive for the whole enumeration.
        let list = unsafe { &mut *(data.0 as *mut Vec<AppWindow>) };
        if let Some(w) = describe(hwnd) {
            list.push(w);
        }
        BOOL(1)
    }
    let mut list: Vec<AppWindow> = Vec::new();
    // SAFETY: the callback only pushes into our Vec.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut list as *mut _ as isize));
    }
    list
}

const TERMINAL_HOSTS: &[&str] = &["windowsterminal.exe", "openconsole.exe", "conhost.exe"];

fn is_kyra_or_its_console(w: &AppWindow) -> bool {
    // SAFETY: trivial process and console queries.
    let (own_pid, console) = unsafe { (GetCurrentProcessId(), GetConsoleWindow()) };
    w.pid == own_pid
        || (!console.is_invalid() && w.hwnd == console.0 as isize)
        || (!console.is_invalid() && TERMINAL_HOSTS.contains(&w.process.as_str()))
}

/// "Inbox - Google Chrome - Work" -> "Inbox". Chrome adds the profile when there are several.
fn page_title(window_title: &str) -> Option<&str> {
    window_title
        .rfind(" - Google Chrome")
        .map(|at| window_title[..at].trim())
}

/// The page title in the topmost Chrome window.
pub fn chrome_page_title() -> Option<String> {
    app_windows()
        .iter()
        .filter(|w| w.process == "chrome.exe")
        .find_map(|w| page_title(&w.title).map(str::to_owned))
}

/// The window the user means by "this window".
pub fn current_window() -> Option<AppWindow> {
    // SAFETY: walking the z-order from the foreground window with read-only calls.
    unsafe {
        let mut hwnd = GetForegroundWindow();
        for _ in 0..64 {
            if hwnd.is_invalid() {
                break;
            }
            if let Some(w) = describe(hwnd)
                && !is_kyra_or_its_console(&w)
            {
                return Some(w);
            }
            hwnd = match GetWindow(hwnd, GW_HWNDNEXT) {
                Ok(next) => next,
                Err(_) => break,
            };
        }
    }
    None
}

fn placement(hwnd: HWND) -> Option<WindowPlacement> {
    let mut wp = WINDOWPLACEMENT {
        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: fills a struct we own for a live window.
    unsafe { GetWindowPlacement(hwnd, &mut wp).ok()? };
    let r = wp.rcNormalPosition;
    Some(WindowPlacement {
        show_cmd: wp.showCmd,
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    })
}

pub fn restore_placement(raw: isize, p: &WindowPlacement) -> ActionResult {
    let hwnd = hwnd_of(raw);
    // SAFETY: the handle is checked with IsWindow before use.
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return ActionResult::not_found("That window has closed since.");
        }
        let wp = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            showCmd: p.show_cmd,
            rcNormalPosition: RECT {
                left: p.left,
                top: p.top,
                right: p.right,
                bottom: p.bottom,
            },
            ptMinPosition: POINT { x: -1, y: -1 },
            ptMaxPosition: POINT { x: -1, y: -1 },
            ..Default::default()
        };
        match SetWindowPlacement(hwnd, &wp) {
            Ok(()) => ActionResult::ok("Done."),
            Err(_) => ActionResult::failed("Windows didn't let me move that window back."),
        }
    }
}

fn with_current(f: impl FnOnce(&AppWindow, HWND) -> ActionResult) -> Outcome {
    let Some(w) = current_window() else {
        return ActionResult::not_found("I can't see a window to work with.").into();
    };
    let hwnd = hwnd_of(w.hwnd);
    let before = placement(hwnd);
    let result = f(&w, hwnd);
    match (result.is_ok(), before) {
        (true, Some(p)) => Outcome::undoable(
            result,
            UndoOp::RestoreWindow {
                hwnd: w.hwnd,
                placement: p,
            },
        ),
        _ => result.into(),
    }
}

pub fn snap(side: &str) -> Outcome {
    with_current(|w, hwnd| {
        // SAFETY: monitor and window calls on a live handle.
        unsafe {
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return ActionResult::failed("I couldn't read the screen size.");
            }
            let work = info.rcWork;
            let width = (work.right - work.left) / 2;
            let height = work.bottom - work.top;
            let x = if side == "right" {
                work.left + width
            } else {
                work.left
            };
            let _ = ShowWindow(hwnd, SW_RESTORE);
            match SetWindowPos(
                hwnd,
                None,
                x,
                work.top,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            ) {
                Ok(()) => {
                    ActionResult::ok(format!("Snapped {} to the {side}.", short_title(&w.title)))
                }
                Err(_) => ActionResult::failed(
                    "Windows didn't let me move that window. It may be running as administrator.",
                ),
            }
        }
    })
}

fn show(cmd: SHOW_WINDOW_CMD, said: &'static str) -> Outcome {
    with_current(|w, hwnd| {
        // SAFETY: ShowWindow on a live handle.
        unsafe {
            let _ = ShowWindow(hwnd, cmd);
        }
        ActionResult::ok(format!("{said} {}.", short_title(&w.title)))
    })
}

pub fn minimize() -> Outcome {
    show(SW_MINIMIZE, "Minimised")
}

pub fn maximize() -> Outcome {
    show(SW_MAXIMIZE, "Maximised")
}

pub fn restore() -> Outcome {
    with_current(|w, hwnd| {
        // SAFETY: ShowWindow and SetForegroundWindow on a live handle.
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            if IsIconic(hwnd).as_bool() {
                let _ = SetForegroundWindow(hwnd);
            }
        }
        ActionResult::ok(format!("Restored {}.", short_title(&w.title)))
    })
}

/// Asks a window to close, the same as clicking its X: the app can still ask to save.
pub fn post_close(raw: isize) -> bool {
    // SAFETY: posting WM_CLOSE to a window handle.
    unsafe { PostMessageW(Some(hwnd_of(raw)), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() }
}

pub fn close_current() -> Outcome {
    let Some(w) = current_window() else {
        return ActionResult::not_found("I can't see a window to close.").into();
    };
    if post_close(w.hwnd) {
        let name = short_title(&w.title);
        Outcome::undoable(
            ActionResult::ok(format!("Closed {name}.")),
            UndoOp::Reopen { name, path: w.path },
        )
    } else {
        ActionResult::failed("That window didn't accept the close.").into()
    }
}

pub fn close_all() -> ActionResult {
    let windows: Vec<AppWindow> = app_windows()
        .into_iter()
        .filter(|w| !is_kyra_or_its_console(w))
        .collect();
    let closed = windows.iter().filter(|w| post_close(w.hwnd)).count();
    ActionResult::ok(format!(
        "Asked {closed} windows to close. Apps with unsaved work will ask first."
    ))
}

/// "Untitled - Notepad" -> "Notepad"; long titles are cut to their app part.
pub fn short_title(title: &str) -> String {
    let part = title.rsplit(" - ").next().unwrap_or(title).trim();
    if part.chars().count() > 40 {
        part.chars().take(40).collect::<String>() + "…"
    } else {
        part.to_owned()
    }
}

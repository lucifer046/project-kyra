//! Opening and closing apps. Known apps come from the alias table; everything else is found
//! by fuzzy-matching the Start menu's shortcuts. Closing asks the app's windows to close, as
//! if you clicked X, so unsaved work still prompts.

use super::util::{pcwstr, wide};
use super::windows_ctl::{AppWindow, app_windows, post_close, short_title};
use crate::apps::{AppEntry, best_match, resolve_alias};
use crate::{Outcome, UndoOp};
use kayra_policy::ActionResult;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

/// Opens a file, exe, shortcut or URI with the shell, like double-clicking it.
fn shell_open(target: &str) -> bool {
    let target = wide(target);
    // SAFETY: ShellExecuteW with static verb and a NUL-terminated target we own.
    let code = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            pcwstr(&target),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    code.0 as isize > 32
}

pub fn open_site(url: &str, name: &str) -> Outcome {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return ActionResult::failed("That doesn't look like a web address.").into();
    }
    if shell_open(url) {
        ActionResult::ok(format!("Opening {name}.")).into()
    } else {
        ActionResult::failed("I couldn't open your browser.").into()
    }
}

/// Opens a report Kayra wrote (an .html or .md file) with its default app. The safety gate
/// has already checked the path.
pub fn open_report(path: &str) -> Outcome {
    let lower = path.to_lowercase();
    if !(lower.ends_with(".html") || lower.ends_with(".md")) || !std::path::Path::new(path).exists()
    {
        return ActionResult::failed("I couldn't find the report.").into();
    }
    if shell_open(path) {
        ActionResult::ok("Opened the report.").into()
    } else {
        ActionResult::failed("I couldn't open the report.").into()
    }
}

/// Opens a folder in File Explorer (the gate allows only Kayra's extension folder).
pub fn open_folder(path: &str) -> Outcome {
    if std::path::Path::new(path).is_dir() && shell_open(path) {
        ActionResult::ok("Opened the folder.").into()
    } else {
        ActionResult::failed("I couldn't open the folder.").into()
    }
}

/// The coding desk: Claude Code, interactive, in a terminal in `folder`. Windows Terminal if
/// it's installed, otherwise a console window.
pub fn coding_session(folder: &str) -> Outcome {
    use std::os::windows::process::CommandExt;
    let dir = std::path::Path::new(folder);
    if !dir.is_dir() {
        return ActionResult::not_found(format!("I can't find the folder {folder}.")).into();
    }
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| folder.to_owned());
    let started = std::process::Command::new("wt.exe")
        .arg("-d")
        .arg(dir)
        .args(["cmd", "/k", "claude"])
        .spawn()
        .or_else(|_| {
            std::process::Command::new("cmd.exe")
                .args(["/k", "claude"])
                .current_dir(dir)
                .creation_flags(0x0000_0010) // CREATE_NEW_CONSOLE
                .spawn()
        });
    match started {
        Ok(_) => ActionResult::ok(format!("Opened Claude Code in {name}.")).into(),
        Err(_) => ActionResult::failed("I couldn't open a terminal.").into(),
    }
}

#[derive(Debug, Clone)]
struct Shortcut {
    name: String,
    path: PathBuf,
}

/// The app catalogue plus Start menu shortcuts (scanned once, on first use).
pub struct AppIndex {
    catalogue: Vec<AppEntry>,
    shortcuts: Mutex<Option<Vec<Shortcut>>>,
}

fn start_menu_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(pd) = std::env::var("ProgramData") {
        dirs.push(PathBuf::from(pd).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Some(roaming) = dirs::config_dir() {
        dirs.push(roaming.join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    dirs
}

fn scan(dir: &Path, out: &mut Vec<Shortcut>, depth: u32) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan(&path, out, depth + 1);
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !matches!(ext.as_str(), "lnk" | "url" | "appref-ms") {
            continue;
        }
        let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let lower = name.to_lowercase();
        if lower.contains("uninstall") || lower.contains("readme") || lower.contains("help") {
            continue;
        }
        out.push(Shortcut {
            name: name.to_owned(),
            path,
        });
    }
}

impl AppIndex {
    pub fn new(catalogue: Vec<AppEntry>) -> Self {
        Self {
            catalogue,
            shortcuts: Mutex::new(None),
        }
    }

    fn find_shortcut(&self, query: &str) -> Option<Shortcut> {
        let mut guard = self.shortcuts.lock().ok()?;
        let list = guard.get_or_insert_with(|| {
            let mut out = Vec::new();
            for d in start_menu_dirs() {
                scan(&d, &mut out, 0);
            }
            tracing::debug!(count = out.len(), "start menu indexed");
            out
        });
        let names: Vec<String> = list.iter().map(|s| s.name.clone()).collect();
        best_match(query, &names).map(|i| list[i].clone())
    }

    pub fn open(&self, name: &str) -> Outcome {
        if name.is_empty() {
            return ActionResult::failed("Which app should I open?").into();
        }
        if let Some(alias) = resolve_alias(name, &self.catalogue)
            && shell_open(&alias.launch)
        {
            return ActionResult::ok(format!("Opening {}.", alias.display)).into();
        }
        if let Some(shortcut) = self.find_shortcut(name)
            && shell_open(&shortcut.path.to_string_lossy())
        {
            return ActionResult::ok(format!("Opening {}.", shortcut.name)).into();
        }
        // Last try: Windows' own App Paths lookup ("open chrome" with no shortcut).
        if !name.contains(['\\', '/', ':']) && shell_open(name) {
            return ActionResult::ok(format!("Opening {name}.")).into();
        }
        ActionResult::not_found(format!("I couldn't find an app called {name}.")).into()
    }

    fn windows_for(&self, name: &str) -> Vec<AppWindow> {
        let all = app_windows();
        if let Some(alias) = resolve_alias(name, &self.catalogue) {
            let title = alias.title.as_deref();
            let by_alias: Vec<AppWindow> = all
                .iter()
                .filter(|w| {
                    alias.processes.contains(&w.process)
                        || title.is_some_and(|t| {
                            w.process == "applicationframehost.exe" && w.title.contains(t)
                        })
                        || (alias.processes.is_empty()
                            && title.is_some_and(|t| w.title.ends_with(t)))
                })
                .cloned()
                .collect();
            if !by_alias.is_empty() {
                return by_alias;
            }
        }
        // Fuzzy: match against the exe name (without .exe) and the app part of the title.
        let labels: Vec<String> = all
            .iter()
            .map(|w| {
                format!(
                    "{} {}",
                    w.process.trim_end_matches(".exe"),
                    short_title(&w.title)
                )
            })
            .collect();
        let Some(i) = best_match(name, &labels) else {
            return Vec::new();
        };
        let process = all[i].process.clone();
        if process == "applicationframehost.exe" {
            vec![all[i].clone()]
        } else {
            all.into_iter().filter(|w| w.process == process).collect()
        }
    }

    pub fn close(&self, name: &str) -> Outcome {
        let targets = self.windows_for(name);
        let Some(first) = targets.first().cloned() else {
            return ActionResult::not_found(format!("I can't see {name} open.")).into();
        };
        let closed = targets.iter().filter(|w| post_close(w.hwnd)).count();
        if closed == 0 {
            return ActionResult::failed(format!("{name} didn't accept the close.")).into();
        }
        let display = resolve_alias(name, &self.catalogue)
            .map(|a| a.display.clone())
            .unwrap_or_else(|| short_title(&first.title));
        let reopen_path = first
            .path
            .filter(|p| !p.to_lowercase().ends_with("applicationframehost.exe"));
        Outcome::undoable(
            ActionResult::ok(format!("Closed {display}.")),
            UndoOp::Reopen {
                name: name.to_owned(),
                path: reopen_path,
            },
        )
    }

    pub fn reopen(&self, name: &str, path: Option<&str>) -> ActionResult {
        if let Some(p) = path
            && shell_open(p)
        {
            return ActionResult::ok("Done.");
        }
        self.open(name).result
    }
}

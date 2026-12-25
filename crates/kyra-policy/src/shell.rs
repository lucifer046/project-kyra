//! Terminal command policy, ported from the Python `classify_shell` (Windows parts only).
//!
//! The rebuild gives Claude no shell tool at all, so today nothing reaches this function from
//! the brain. It is kept so that any future "run this command" feature starts behind the same
//! rules: the command is parsed and judged on which program, doing what, to where, how broadly.

use crate::classify::{Risk, Verdict};

const SHELL_METACHARS: &[&str] = &["&", "|", ";", "`", "$(", ">", "<", "\n", "\r"];

const DENY_EXECUTABLES: &[&str] = &[
    "format",
    "diskpart",
    "fdisk",
    "mkfs",
    "dd",
    "cipher",
    "vssadmin",
    "wbadmin",
    "bcdedit",
    "reg",
    "regedit",
    "sc",
    "netsh",
    "bcdboot",
    "attrib",
    "takeown",
    "icacls",
    "cacls",
    "schtasks",
    "at",
    "wmic",
    "rundll32",
    "mshta",
    "regsvr32",
    "certutil",
    "powershell",
    "pwsh",
    "cmd",
    "wscript",
    "cscript",
    "bash",
    "sh",
    "wsl",
];

const PROCESS_KILLERS: &[&str] = &["taskkill", "tskill", "pskill", "killall", "pkill", "kill"];

const DELETE_EXECUTABLES: &[&str] = &["del", "erase", "rd", "rmdir", "rm", "remove-item", "ri"];
const RECURSIVE_FLAGS: &[&str] = &[
    "/s",
    "/q",
    "-r",
    "-rf",
    "-fr",
    "-recurse",
    "--recursive",
    "-force",
];

const ALLOW_EXECUTABLES: &[&str] = &[
    "echo",
    "whoami",
    "hostname",
    "date",
    "time",
    "ver",
    "cd",
    "ipconfig",
    "ping",
    "tracert",
    "nslookup",
    "systeminfo",
    "tasklist",
    "git",
    "python",
    "pip",
    "node",
    "npm",
    "where",
    "dir",
    "type",
];

const INTERPRETERS: &[&str] = &[
    "python", "python3", "node", "pip", "pip3", "npm", "perl", "ruby", "lua",
];
const INLINE_CODE_FLAGS: &[&str] = &["-c", "-e", "-m", "--eval", "-p", "--print", "-x", "--exec"];
const GIT_READ_ONLY: &[&str] = &[
    "status",
    "log",
    "diff",
    "show",
    "branch",
    "remote",
    "--version",
    "blame",
    "shortlog",
    "describe",
    "tag",
];

/// Inside these trees nothing is ever a legitimate delete target.
const PROTECTED_TREES: &[&str] = &[
    "c:\\windows",
    "c:\\program files",
    "c:\\program files (x86)",
    "c:\\programdata",
    "c:\\system volume information",
    "c:\\boot",
    "c:\\recovery",
];

/// Protected as a target only: deleting the Users folder is catastrophic, deleting a file in
/// your own folder is ordinary.
const PROTECTED_EXACT: &[&str] = &["c:", "c:\\users"];

const PROTECTED_ENV: &[&str] = &[
    "%systemroot%",
    "%windir%",
    "%programfiles%",
    "%programdata%",
    "%userprofile%",
    "$env:systemroot",
    "$env:windir",
    "$env:userprofile",
    "~",
];

/// Splits like a Windows command line: whitespace separates, double quotes group.
fn split_args(text: &str) -> Option<Vec<String>> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut has_token = false;
    for c in text.chars() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                has_token = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if has_token {
                    args.push(std::mem::take(&mut current));
                    has_token = false;
                }
            }
            c => {
                current.push(c);
                has_token = true;
            }
        }
    }
    if in_quotes {
        return None;
    }
    if has_token {
        args.push(current);
    }
    Some(args)
}

/// `C:\Windows\System32\format.exe` -> `format`.
fn stem(executable: &str) -> String {
    let name = executable.trim().trim_matches('"').replace('/', "\\");
    let base = name.rsplit('\\').next().unwrap_or(&name).to_lowercase();
    for ext in [".exe", ".com", ".bat", ".cmd", ".ps1", ".msc"] {
        if let Some(stripped) = base.strip_suffix(ext) {
            return stripped.to_owned();
        }
    }
    base
}

/// Collapses `.` and `..`, normalises separators and case. Returns "" for a drive root.
fn normalise(path: &str) -> String {
    let lowered = path
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .replace('/', "\\")
        .to_lowercase();
    let mut parts: Vec<&str> = Vec::new();
    for part in lowered.split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.len() > 1 {
                    parts.pop();
                }
            }
            p => parts.push(p),
        }
    }
    parts.join("\\")
}

/// True when a path must never be a destructive target. Shared by the shell rule and by any
/// file executor, so there is one definition of "somewhere that must never be deleted".
pub fn is_protected_path(token: &str) -> bool {
    let raw = token.trim().trim_matches('"').trim_matches('\'');
    if raw.is_empty() {
        return false;
    }
    let lowered = raw.to_lowercase();
    if PROTECTED_ENV.iter().any(|env| lowered.starts_with(env)) {
        return true;
    }
    if raw == "\\" || raw == "/" {
        return true;
    }
    let has_wildcard = raw.contains('*') || raw.contains('?');
    let normalised = normalise(raw);
    if normalised.is_empty() {
        return true;
    }
    // A bare drive root on any drive, with or without wildcards.
    let bytes = normalised.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && normalised[2..].trim_matches('*').is_empty() {
        return true;
    }
    for tree in PROTECTED_TREES {
        if normalised == *tree || normalised.starts_with(&format!("{tree}\\")) {
            return true;
        }
    }
    if PROTECTED_EXACT.contains(&normalised.as_str()) {
        return true;
    }
    if has_wildcard {
        let parent = normalised.rsplit_once('\\').map(|(p, _)| p).unwrap_or("");
        if PROTECTED_EXACT.contains(&parent) {
            return true;
        }
    }
    false
}

/// The policy verdict for a terminal command line.
pub fn classify_shell(command: &str) -> Verdict {
    let text = command.trim();
    if text.is_empty() {
        return Verdict::new(Risk::Deny, "empty command");
    }
    // 1. Shell syntax (chaining, piping, redirection) defeats every later check.
    if SHELL_METACHARS.iter().any(|m| text.contains(m)) {
        return Verdict::new(
            Risk::Deny,
            "chained or redirected shell syntax is not permitted",
        );
    }
    let Some(argv) = split_args(text) else {
        return Verdict::new(Risk::Deny, "the command could not be parsed safely");
    };
    let Some(first) = argv.first() else {
        return Verdict::new(Risk::Deny, "empty command");
    };
    let stem = stem(first);
    let args = &argv[1..];
    let lowered: Vec<String> = args.iter().map(|a| a.to_lowercase()).collect();

    // 2. Programs with no legitimate voice-driven use, including nested interpreters.
    if DENY_EXECUTABLES.contains(&stem.as_str()) || stem.starts_with("mkfs.") {
        return Verdict::new(
            Risk::Deny,
            format!("'{stem}' can damage the system and is not allowed this way"),
        );
    }
    // 3. Closing programs has a target-resolved handler; name-wide sweeps kill the wrong windows.
    if PROCESS_KILLERS.contains(&stem.as_str()) {
        return Verdict::new(
            Risk::Deny,
            "closing programs by name can kill unrelated windows; ask me to close the specific app instead",
        );
    }
    // 4. Deletes, judged by scope.
    if DELETE_EXECUTABLES.contains(&stem.as_str()) {
        let recursive = lowered
            .iter()
            .any(|a| RECURSIVE_FLAGS.contains(&a.as_str()));
        let targets: Vec<&String> = args
            .iter()
            .filter(|a| {
                !a.starts_with('-')
                    && !(a.starts_with('/')
                        && a.len() <= 5
                        && a[1..].chars().all(|c| c.is_ascii_alphabetic()))
            })
            .collect();
        for t in &targets {
            if is_protected_path(t) {
                return Verdict::new(Risk::Deny, "that would delete a protected system location");
            }
            if recursive && (t.contains('*') || t.contains('?')) {
                return Verdict::new(Risk::Deny, "a recursive wildcard delete is not permitted");
            }
        }
        if targets.is_empty() {
            return Verdict::new(
                Risk::Deny,
                "a delete with no explicit target is not permitted",
            );
        }
        if recursive {
            return Verdict::new(
                Risk::Confirm,
                "this deletes a folder and everything inside it",
            );
        }
        return Verdict::new(Risk::Confirm, "this deletes files");
    }
    // 5. Shutdown through the shell needs the same confirmation as the first-class action.
    if stem == "shutdown" {
        return Verdict::new(Risk::Confirm, "this shuts down or restarts the computer");
    }
    // 6. Raw device writes.
    let lowered_text = text.to_lowercase();
    if lowered_text.contains("\\\\.\\physicaldrive") || lowered_text.contains("\\\\.\\") {
        return Verdict::new(Risk::Deny, "raw disk access is not permitted");
    }
    // 7. Read-only utilities run directly; interpreters and git only in their read-only forms.
    if INTERPRETERS.contains(&stem.as_str())
        && lowered
            .iter()
            .any(|a| INLINE_CODE_FLAGS.contains(&a.as_str()))
    {
        return Verdict::new(
            Risk::Confirm,
            format!("'{stem}' with inline code can do anything"),
        );
    }
    if stem == "git"
        && lowered
            .first()
            .is_none_or(|a| !GIT_READ_ONLY.contains(&a.as_str()))
    {
        return Verdict::new(
            Risk::Confirm,
            "that git command can change or discard your work",
        );
    }
    if ALLOW_EXECUTABLES.contains(&stem.as_str()) {
        return Verdict::allow();
    }
    // 8. Unknown: confirm rather than guess.
    Verdict::new(
        Risk::Confirm,
        format!("I don't recognise '{stem}', so I'd rather check first"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn risk(cmd: &str) -> Risk {
        classify_shell(cmd).risk
    }

    #[test]
    fn chaining_is_denied() {
        assert_eq!(risk("dir & del x"), Risk::Deny);
        assert_eq!(risk("echo hi > out.txt"), Risk::Deny);
    }

    #[test]
    fn dangerous_programs_are_denied() {
        assert_eq!(risk("format c:"), Risk::Deny);
        assert_eq!(risk("C:\\Windows\\System32\\FORMAT.COM d:"), Risk::Deny);
        assert_eq!(risk("powershell -c whoami"), Risk::Deny);
        assert_eq!(risk("taskkill /im chrome.exe"), Risk::Deny);
    }

    #[test]
    fn deletes_by_scope() {
        assert_eq!(risk("del C:\\Windows\\system.ini"), Risk::Deny);
        assert_eq!(risk("rd /s /q C:\\"), Risk::Deny);
        assert_eq!(risk("rm -rf *"), Risk::Deny);
        assert_eq!(risk("del"), Risk::Deny);
        assert_eq!(risk("del C:\\Users\\me\\notes.txt"), Risk::Confirm);
        assert_eq!(risk("rd /s C:\\Users\\me\\build"), Risk::Confirm);
    }

    #[test]
    fn dot_dot_cannot_escape() {
        assert!(is_protected_path("C:\\Users\\me\\..\\..\\Windows\\x.dll"));
        assert!(is_protected_path("C:\\Users"));
        assert!(!is_protected_path("C:\\Users\\me\\file.txt"));
        assert!(is_protected_path("D:\\"));
        assert!(is_protected_path("%windir%\\temp"));
    }

    #[test]
    fn read_only_is_allowed() {
        assert_eq!(risk("ipconfig /all"), Risk::Allow);
        assert_eq!(risk("git status"), Risk::Allow);
        assert_eq!(risk("git clean -fdx"), Risk::Confirm);
        assert_eq!(risk("python -c \"print(1)\""), Risk::Confirm);
        assert_eq!(risk("someunknown.exe"), Risk::Confirm);
    }

    #[test]
    fn unbalanced_quotes_are_denied() {
        assert_eq!(risk("del \"C:\\Users"), Risk::Deny);
    }
}

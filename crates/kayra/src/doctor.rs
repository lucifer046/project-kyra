//! `kayra doctor`: checks the PC for what Kayra needs and says what to fix.
//! Milestone 1 checks the basics; speech languages, the microphone, package identity and the
//! Chrome extension join as their milestones land.

use kayra_core::{Config, Paths};
use kayra_store::Store;
use std::process::Command;

fn line(ok: bool, what: &str, detail: &str) {
    let mark = if ok { "ok  " } else { "FIX " };
    println!("{mark} {what}: {detail}");
}

pub fn run() -> anyhow::Result<()> {
    println!("Kayra {} health check\n", crate::VERSION);
    let paths = Paths::detect();

    let os = std::env::consts::OS;
    line(
        os == "windows",
        "Windows",
        if os == "windows" {
            "yes"
        } else {
            "Kayra's PC control needs Windows 10 or 11"
        },
    );

    let (_, err) = Config::load(&paths.config_file());
    match err {
        None => line(true, "Config", &paths.config_file().display().to_string()),
        Some(e) => line(false, "Config", &e),
    }

    match Store::open(&paths.database()) {
        Ok(_) => line(true, "Database", &paths.database().display().to_string()),
        Err(e) => line(false, "Database", &e.to_string()),
    }

    // Claude Code is the brain from milestone 2. Checked now so you can install it early.
    let claude = Command::new(if cfg!(windows) {
        "claude.cmd"
    } else {
        "claude"
    })
    .arg("--version")
    .output()
    .or_else(|_| Command::new("claude").arg("--version").output());
    match claude {
        Ok(out) if out.status.success() => line(
            true,
            "Claude Code",
            String::from_utf8_lossy(&out.stdout).trim(),
        ),
        _ => line(
            false,
            "Claude Code",
            "not found. Install it from https://claude.com/claude-code and sign in once by running claude. PC commands work without it.",
        ),
    }

    println!("\nLogs: {}", paths.logs().display());
    Ok(())
}

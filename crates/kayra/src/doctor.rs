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

    // How this Kayra was installed, and whether a newer release exists.
    {
        let kind = std::env::current_exe()
            .map(|exe| kayra_update::install_kind(&exe))
            .unwrap_or(kayra_update::InstallKind::Dev);
        let what = match kind {
            kayra_update::InstallKind::Packaged => "installed package (Windows keeps it updated)",
            kayra_update::InstallKind::Portable(_) => "portable folder (updates itself)",
            kayra_update::InstallKind::Dev => "development build",
        };
        line(true, "Install", what);
        #[cfg(windows)]
        line(
            true,
            "Starts with Windows",
            if kayra_hands::startup_enabled() {
                "yes"
            } else {
                "no (say \"start with Windows\")"
            },
        );
        let (config, _) = Config::load(&paths.config_file());
        if config.updates.enabled
            && let Some(current) = kayra_update::Version::parse(crate::VERSION)
        {
            match kayra_update::check(&config.updates, &current) {
                Ok(Some(r)) => line(
                    true,
                    "Updates",
                    &format!("Kayra {} is available", r.version),
                ),
                Ok(None) => line(true, "Updates", "this is the latest release"),
                Err(e) => line(false, "Updates", &format!("couldn't check: {e}")),
            }
        }
    }

    // The Chrome bridge port. Kayra itself listens there while it runs.
    {
        let (config, _) = Config::load(&paths.config_file());
        let port = config.browser.port;
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let busy =
            std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(300))
                .is_ok();
        if !config.browser.enabled {
            line(
                true,
                "Chrome bridge",
                "turned off in config.toml ([browser] enabled = false)",
            );
        } else if busy {
            line(
                true,
                "Chrome bridge",
                &format!(
                    "port {port} is in use (fine if Kayra is running; otherwise another program has it)"
                ),
            );
        } else {
            line(
                true,
                "Chrome bridge",
                &format!(
                    "port {port} is free; Kayra listens there when it runs. Load extension\\kayra-bridge in chrome://extensions once (see docs/browser.md)"
                ),
            );
        }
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

    // One real turn with the configured brain, so a CLI update that changed a flag shows up
    // here rather than mid-use.
    let (config, _) = Config::load(&paths.config_file());
    for name in ["codex", "freebuff"] {
        let wanted =
            config.brain.primary == name || config.brain.fallbacks.iter().any(|f| f == name);
        if wanted {
            match kayra_brain::find_on_path(name) {
                Some(p) => line(true, name, &p.display().to_string()),
                None => line(false, name, "configured as a brain but not found on PATH"),
            }
        }
    }
    {
        println!(
            "     Brain test turn with \"{}\" (uses a little of your plan)...",
            config.brain.primary
        );
        let ctx = kayra_brain::BrainContext {
            workdir: paths.data_dir.join("brain"),
            mcp_config: None,
            kayra_exe: None,
        };
        let brain = kayra_brain::build_brain(&config.brain, &ctx);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let outcome = rt.block_on(async {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let request = kayra_brain::TurnRequest {
                text: "Reply with the single word ready.".into(),
                history: vec![],
                memory: vec![],
            };
            let turn =
                tokio::time::timeout(std::time::Duration::from_secs(90), brain.turn(request, tx))
                    .await;
            let mut said = Vec::new();
            while let Ok(kayra_brain::BrainEvent::Sentence(s)) = rx.try_recv() {
                said.push(s);
            }
            (turn, said.join(" "))
        });
        println!();
        match outcome {
            (Ok(Ok(())), said) => line(
                true,
                "Brain",
                &format!("{} answered: {said}", config.brain.primary),
            ),
            (Ok(Err(e)), _) => line(
                false,
                "Brain",
                &format!("{e}. If a flag was rejected, update Claude Code or report it."),
            ),
            (Err(_), _) => line(false, "Brain", "no answer within 90 seconds"),
        }
    }

    println!("\nLogs: {}", paths.logs().display());
    Ok(())
}

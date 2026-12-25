//! `kyra.exe`: the always-running core.
//!
//! ```text
//! kyra                 start Kyra (tray icon, hotkeys, typed commands in this console)
//! kyra run "<text>"    run one command and exit
//! kyra actions         show the latest safety-gate decisions
//! kyra doctor          check this PC for what Kyra needs
//! kyra mcp             serve Kyra's tools over MCP (Claude Code starts this itself)
//! kyra --version       print the version
//! kyra --background    start Kyra without a console (Windows sign-in uses this)
//! ```

// Release packages: a windowed app, so nothing flashes up at sign-in.
#![cfg_attr(all(windows, feature = "gui"), windows_subsystem = "windows")]

mod doctor;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod voice;

use anyhow::Result;
use kyra_core::{Catalogue, Config, Core, Event, Paths, Source};
use kyra_store::Store;
use std::io::{BufRead, Write};
use std::sync::Arc;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn hands(catalogue: &Catalogue) -> Arc<dyn kyra_hands::Hands> {
    #[cfg(windows)]
    {
        Arc::from(kyra_hands::native(catalogue.app.clone()))
    }
    #[cfg(not(windows))]
    {
        // Development on another OS: every action is recorded, nothing touches the machine.
        let _ = catalogue;
        Arc::new(kyra_hands::FakeHands::new())
    }
}

/// Logs go to %LOCALAPPDATA%\Kyra\logs\kyra.log.<date>, one line per event.
fn init_logging(paths: &Paths) -> tracing_appender::non_blocking::WorkerGuard {
    use tracing_subscriber::EnvFilter;
    let appender = tracing_appender::rolling::daily(paths.logs(), "kyra.log");
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let filter = EnvFilter::try_from_env("KYRA_LOG").unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(writer)
        .with_ansi(false)
        .init();
    guard
}

/// Writes the MCP config that tells the brain's Claude Code to start `kyra mcp`.
fn write_mcp_config(paths: &Paths) -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = paths.data_dir.join("brain");
    std::fs::create_dir_all(&dir).ok()?;
    let file = dir.join("kyra-mcp.json");
    let config = serde_json::json!({
        "mcpServers": { "kyra": { "type": "stdio", "command": exe.display().to_string(), "args": ["mcp"] } }
    });
    std::fs::write(&file, serde_json::to_string_pretty(&config).ok()?).ok()?;
    Some(file)
}

/// The brain: Claude Code headless, in its own folder, with only Kyra's tools.
/// The brain chosen in config.toml `[brain]` (Claude by default; Codex, Freebuff or a
/// custom CLI if configured), with Kyra's tools available to the brains that can use them.
fn build_brain(paths: &Paths) -> Arc<dyn kyra_brain::Brain> {
    let (config, _) = Config::load(&paths.config_file());
    let ctx = kyra_brain::BrainContext {
        workdir: paths.data_dir.join("brain"),
        mcp_config: write_mcp_config(paths),
        kyra_exe: std::env::current_exe().ok(),
    };
    kyra_brain::build_brain(&config.brain, &ctx)
}

fn build_core(paths: &Paths) -> Result<(Arc<Core>, Config)> {
    let brain = build_brain(paths);
    build_core_with(paths, brain)
}

fn build_core_with(
    paths: &Paths,
    brain: Arc<dyn kyra_brain::Brain>,
) -> Result<(Arc<Core>, Config)> {
    let (config, config_error) = Config::load(&paths.config_file());
    if let Some(e) = config_error {
        eprintln!("Your config file has a mistake, so Kyra is using defaults for now: {e}");
        tracing::warn!(error = %e, "config");
    } else if !paths.config_file().exists() {
        let _ = config.save(&paths.config_file());
    }
    let store = Store::open(&paths.database())?;
    let (catalogue, catalogue_error) = Catalogue::load(paths);
    if let Some(e) = catalogue_error {
        eprintln!(
            "Your catalog.toml has a mistake, so Kyra is using the built-in apps and sites only: {e}"
        );
        tracing::warn!(error = %e, "catalogue");
    }
    let core = Core::new(&config, &catalogue, hands(&catalogue), brain, store);
    core.set_paths(paths.clone());
    Ok((Arc::new(core), config))
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .thread_name("kyra-core")
        .build()?)
}

/// Prints what Kyra says, as it says it. Milestone 3 speaks these lines.
fn spawn_printer(core: &Core, rt: &tokio::runtime::Runtime) {
    let mut events = core.subscribe();
    rt.spawn(async move {
        while let Ok(event) = events.recv().await {
            match event {
                Event::Said(text) => {
                    println!("Kyra: {text}");
                    print!("> ");
                    let _ = std::io::stdout().flush();
                }
                Event::TimerFinished(label) => {
                    println!("\nKyra: Your {label} is done.");
                    print!("> ");
                    let _ = std::io::stdout().flush();
                    #[cfg(windows)]
                    tray::notify_timer(&label);
                }
                _ => {}
            }
        }
    });
}

/// `kyra mcp`: MCP over stdio. Forwards to the running Kyra if there is one, so tool calls
/// share its safety gate, confirmations and undo; otherwise runs a core of its own.
fn run_mcp() -> Result<()> {
    let paths = Paths::detect();
    let _guard = init_logging(&paths);
    let rt = runtime()?;
    rt.block_on(async {
        if let Some(client) = kyra_link::CoreClient::connect(&paths.data_dir).await {
            tracing::info!("mcp: forwarding to the running Kyra");
            let client = tokio::sync::Mutex::new(client);
            kyra_mcp::serve_stdio(|tool, args| {
                let client = &client;
                async move { client.lock().await.call_tool(&tool, &args).await }
            })
            .await?;
        } else {
            tracing::info!("mcp: Kyra isn't running, using a local core");
            let (core, _) = build_core_with(&paths, Arc::new(kyra_brain::NoBrain))?;
            // Routines saved now are picked up by Kyra when it next starts.
            let _ = core.load_routines(paths.routines_file());
            kyra_mcp::serve_stdio(|tool, args| {
                let core = core.clone();
                async move {
                    let result = core.call_tool(&tool, &args).await;
                    match result {
                        Ok(text) if text.starts_with(kyra_core::NEEDS_CONFIRMATION) => Err(
                            "This needs the user's spoken or typed yes, and Kyra isn't running to ask. Ask them to start Kyra and try again."
                                .to_owned(),
                        ),
                        other => other,
                    }
                }
            })
            .await?;
        }
        anyhow::Ok(())
    })
}

fn run_once(text: &str) -> Result<()> {
    let paths = Paths::detect();
    let _guard = init_logging(&paths);
    let (core, _) = build_core(&paths)?;
    let rt = runtime()?;
    let reply = rt.block_on(core.handle(text, Source::Typed));
    if !reply.say.is_empty() {
        println!("{}", reply.say);
    }
    Ok(())
}

fn show_actions() -> Result<()> {
    let paths = Paths::detect();
    let store = Store::open(&paths.database())?;
    let rows = store.recent_audit(25)?;
    if rows.is_empty() {
        println!("No actions yet.");
    }
    for r in rows {
        let reason = if r.reason.is_empty() {
            String::new()
        } else {
            format!(" ({})", r.reason)
        };
        println!(
            "{:<8} {:<10} {:<40} {}{}",
            r.risk, r.outcome, r.action, r.message, reason
        );
    }
    Ok(())
}

/// Reads typed commands from the console until it closes.
fn spawn_console(
    core: Arc<Core>,
    handle: tokio::runtime::Handle,
    on_quit: impl Fn() + Send + 'static,
) {
    std::thread::Builder::new()
        .name("kyra-console".into())
        .spawn(move || {
            println!("Kyra {VERSION} is running. Type a command, for example \"open notepad\" or \"set volume to 30%\".");
            print!("> ");
            let _ = std::io::stdout().flush();
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                if line.trim().is_empty() {
                    print!("> ");
                    let _ = std::io::stdout().flush();
                    continue;
                }
                let reply = handle.block_on(core.handle(&line, Source::Typed));
                if !reply.spoke {
                    print!("> ");
                    let _ = std::io::stdout().flush();
                }
                if reply.quit {
                    on_quit();
                    break;
                }
            }
        })
        .expect("console thread");
}

fn run_app() -> Result<()> {
    let paths = Paths::detect();
    // Kyra was called Kayra: move the old folders over once, before anything reads them.
    let moved = paths.migrate_from_kayra();
    let _guard = init_logging(&paths);
    tracing::info!(version = VERSION, "starting");
    if !moved.is_empty() {
        tracing::info!(?moved, "moved Kayra's files to Kyra");
    }
    #[cfg(windows)]
    if kyra_hands::migrate_startup_name() {
        tracing::info!("moved the start-with-Windows entry from Kayra to Kyra");
    }

    #[cfg(windows)]
    let _instance = match tray::single_instance() {
        Some(lock) => lock,
        None => {
            println!("Kyra is already running. Look for its icon in the system tray.");
            return Ok(());
        }
    };

    // A portable install swaps in an update it downloaded earlier, then starts the new exe.
    if let Ok(exe) = std::env::current_exe()
        && let kyra_update::InstallKind::Portable(dir) = kyra_update::install_kind(&exe)
    {
        kyra_update::cleanup_old(&dir);
        match kyra_update::apply_pending(&dir, &paths.data_dir.join("updates")) {
            Ok(Some(version)) => {
                tracing::info!(%version, "update applied; starting the new version");
                #[cfg(windows)]
                drop(_instance);
                let _ = std::process::Command::new(&exe)
                    .args(std::env::args().skip(1))
                    .spawn();
                return Ok(());
            }
            Ok(None) => {}
            Err(e) => tracing::warn!(error = %e, "update not applied"),
        }
    }

    // On by default, once: switching it off later lasts.
    #[cfg(windows)]
    if kyra_hands::enable_startup_by_default(&paths.data_dir.join("startup-default-applied")) {
        tracing::info!("Kyra now starts with Windows");
    }

    let brain = build_brain(&paths);
    let (core, config) = build_core_with(&paths, brain.clone())?;
    let rt = runtime()?;
    spawn_printer(&core, &rt);

    // The UI and the brain's `kyra mcp` reach the core through this local link.
    if let Err(e) = rt.block_on(kyra_core::link::serve(core.clone(), &paths.data_dir)) {
        tracing::warn!(error = %e, "tool endpoint did not start; the brain can talk but not act");
    }
    // The Chrome bridge: the Kyra Bridge extension connects to it on its own.
    if config.browser.enabled {
        match rt.block_on(kyra_bridge::Bridge::start(&config.browser)) {
            Ok(bridge) => {
                tracing::info!(port = ?bridge.port(), "Chrome bridge listening");
                core.attach_browser(bridge);
            }
            Err(e) => tracing::warn!(
                error = %e,
                port = config.browser.port,
                "Chrome bridge did not start; is another Kyra running?"
            ),
        }
    }
    // Keep Kyra's copy of the Chrome extension current (an update may bring a new one).
    if let Err(e) = kyra_core::extension::sync_extension(&paths.data_dir) {
        tracing::info!(error = %e, "extension copy not refreshed");
    }

    // Research reports run in the background with Claude Code's web tools.
    core.enable_background();
    core.set_researcher(
        Arc::new(kyra_brain::ClaudeResearcher {
            settings: config.research.clone(),
            workdir: paths.data_dir.join("research"),
        }),
        config.research.clone(),
    );

    // Updates: a quiet check three minutes after start, then once a day.
    if config.updates.enabled {
        let c = core.clone();
        rt.spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(180)).await;
            loop {
                if let Some(news) = c.check_for_updates(true).await {
                    c.announce(&news);
                }
                tokio::time::sleep(std::time::Duration::from_secs(24 * 3600)).await;
            }
        });
    }

    // Routines: triggers are checked every few seconds; the file is reloaded when you edit it.
    if let Some(e) = core.load_routines(paths.routines_file()) {
        eprintln!(
            "Your routines.toml has a mistake, so no routines will run until it's fixed: {e}"
        );
        tracing::warn!(error = %e, "routines");
    }
    rt.spawn(kyra_core::routines::routine_loop(core.clone()));

    if !moved.is_empty() {
        core.announce("I'm Kyra now. Your settings, routines and memories came with me.");
    }

    // Saved page recipes (docs/browser.md).
    if let Some(e) = core.load_recipes(paths.recipes_file()) {
        eprintln!(
            "Your recipes.toml has a mistake, so saved recipes can't be used until it's fixed: {e}"
        );
        tracing::warn!(error = %e, "recipes");
    }

    // Proactive suggestions: a look every 30 seconds, speaking only when it's worth it
    // ([suggestions] in config.toml; "stop suggestions" for this run).
    rt.spawn(kyra_core::proactive::proactive_loop(core.clone()));

    // Once a minute: brains close idle processes (Claude after 10 minutes) and re-probe.
    let idle_brain = brain.clone();
    rt.spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            tick.tick().await;
            idle_brain.maintain();
        }
    });

    #[cfg(windows)]
    {
        let quitter = tray::Quitter::current_thread();
        let quit_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let push_to_talk = voice::start(
            core.clone(),
            rt.handle().clone(),
            config.voice.clone(),
            quit_flag.clone(),
        );
        if config.console || cfg!(not(feature = "gui")) {
            #[cfg(feature = "gui")]
            {
                use windows::Win32::System::Console::AllocConsole;
                // SAFETY: gives this windowed process a console for typed commands.
                let _ = unsafe { AllocConsole() };
            }
            let q = quitter;
            spawn_console(core.clone(), rt.handle().clone(), move || q.quit());
        }
        if config.ui.orb {
            tray::open_ui(&core, "orb");
        }
        tray::run(
            core.clone(),
            &config,
            rt.handle().clone(),
            quitter,
            &paths,
            push_to_talk,
        )?;
        quit_flag.store(true, std::sync::atomic::Ordering::SeqCst);
        // Tell the UI and the voice threads; give the link a moment to deliver it.
        core.shutdown();
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    #[cfg(not(windows))]
    {
        let _ = config;
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        spawn_console(core, rt.handle().clone(), move || {
            let _ = tx.send(());
        });
        let _ = rx.recv();
    }
    tracing::info!("stopped");
    Ok(())
}

/// In a windowed (gui) build, subcommands print to the terminal that started them.
#[cfg(all(windows, feature = "gui"))]
fn attach_parent_console() {
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // SAFETY: attaching to the parent's console, if it has one; failure just means no output.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(all(windows, feature = "gui"))]
    if !matches!(
        args.first().map(String::as_str),
        None | Some("--background" | "mcp")
    ) {
        attach_parent_console();
    }
    match args.first().map(String::as_str) {
        None | Some("--background") => run_app(),
        Some("--version" | "-V" | "version") => {
            println!("kyra {VERSION}");
            Ok(())
        }
        Some("run") => {
            let text = args[1..].join(" ");
            if text.trim().is_empty() {
                eprintln!("Usage: kyra run \"open notepad\"");
                std::process::exit(2);
            }
            run_once(&text)
        }
        Some("actions") => show_actions(),
        Some("doctor") => doctor::run(),
        Some("mcp") => run_mcp(),
        Some("--help" | "-h" | "help") => {
            println!(
                "kyra {VERSION}\n\nUsage:\n  kyra                 start Kyra\n  kyra run \"<text>\"    run one command and exit\n  kyra actions         show recent safety decisions\n  kyra doctor          check this PC\n  kyra mcp             serve Kyra's tools to Claude Code\n  kyra --version       print the version\n  kyra --background    start Kyra without a console"
            );
            Ok(())
        }
        Some(other) => {
            eprintln!("Unknown command {other:?}. Try kyra --help.");
            std::process::exit(2);
        }
    }
}

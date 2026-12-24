//! `kayra.exe`: the always-running core.
//!
//! ```text
//! kayra                 start Kayra (tray icon, hotkeys, typed commands in this console)
//! kayra run "<text>"    run one command and exit
//! kayra actions         show the latest safety-gate decisions
//! kayra doctor          check this PC for what Kayra needs
//! kayra --version       print the version
//! ```

mod doctor;
#[cfg(windows)]
mod tray;

use anyhow::Result;
use kayra_core::{Catalogue, Config, Core, Event, Paths, Source};
use kayra_store::Store;
use std::io::{BufRead, Write};
use std::sync::Arc;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn hands(catalogue: &Catalogue) -> Arc<dyn kayra_hands::Hands> {
    #[cfg(windows)]
    {
        Arc::from(kayra_hands::native(catalogue.app.clone()))
    }
    #[cfg(not(windows))]
    {
        // Development on another OS: every action is recorded, nothing touches the machine.
        let _ = catalogue;
        Arc::new(kayra_hands::FakeHands::new())
    }
}

/// Logs go to %LOCALAPPDATA%\Kayra\logs\kayra.log.<date>, one line per event.
fn init_logging(paths: &Paths) -> tracing_appender::non_blocking::WorkerGuard {
    use tracing_subscriber::EnvFilter;
    let appender = tracing_appender::rolling::daily(paths.logs(), "kayra.log");
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let filter = EnvFilter::try_from_env("KAYRA_LOG").unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(writer)
        .with_ansi(false)
        .init();
    guard
}

fn build_core(paths: &Paths) -> Result<(Arc<Core>, Config)> {
    let (config, config_error) = Config::load(&paths.config_file());
    if let Some(e) = config_error {
        eprintln!("Your config file has a mistake, so Kayra is using defaults for now: {e}");
        tracing::warn!(error = %e, "config");
    } else if !paths.config_file().exists() {
        let _ = config.save(&paths.config_file());
    }
    let store = Store::open(&paths.database())?;
    let (catalogue, catalogue_error) = Catalogue::load(paths);
    if let Some(e) = catalogue_error {
        eprintln!(
            "Your catalog.toml has a mistake, so Kayra is using the built-in apps and sites only: {e}"
        );
        tracing::warn!(error = %e, "catalogue");
    }
    let core = Core::new(
        &config,
        &catalogue,
        hands(&catalogue),
        Arc::new(kayra_brain::NoBrain),
        store,
    );
    Ok((Arc::new(core), config))
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .thread_name("kayra-core")
        .build()?)
}

/// Prints what Kayra says, as it says it. Milestone 3 speaks these lines.
fn spawn_printer(core: &Core, rt: &tokio::runtime::Runtime) {
    let mut events = core.subscribe();
    rt.spawn(async move {
        while let Ok(event) = events.recv().await {
            match event {
                Event::Said(text) => {
                    println!("Kayra: {text}");
                    print!("> ");
                    let _ = std::io::stdout().flush();
                }
                Event::TimerFinished(label) => {
                    println!("\nKayra: Your {label} is done.");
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
        .name("kayra-console".into())
        .spawn(move || {
            println!("Kayra {VERSION} is running. Type a command, for example \"open notepad\" or \"set volume to 30%\".");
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
    let _guard = init_logging(&paths);
    tracing::info!(version = VERSION, "starting");

    #[cfg(windows)]
    let _instance = match tray::single_instance() {
        Some(lock) => lock,
        None => {
            println!("Kayra is already running. Look for its icon in the system tray.");
            return Ok(());
        }
    };

    let (core, config) = build_core(&paths)?;
    let rt = runtime()?;
    spawn_printer(&core, &rt);

    #[cfg(windows)]
    {
        let quitter = tray::Quitter::current_thread();
        if config.console {
            let q = quitter;
            spawn_console(core.clone(), rt.handle().clone(), move || q.quit());
        }
        tray::run(core, &config, rt.handle().clone(), quitter, &paths)?;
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

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => run_app(),
        Some("--version" | "-V" | "version") => {
            println!("kayra {VERSION}");
            Ok(())
        }
        Some("run") => {
            let text = args[1..].join(" ");
            if text.trim().is_empty() {
                eprintln!("Usage: kayra run \"open notepad\"");
                std::process::exit(2);
            }
            run_once(&text)
        }
        Some("actions") => show_actions(),
        Some("doctor") => doctor::run(),
        Some("--help" | "-h" | "help") => {
            println!(
                "kayra {VERSION}\n\nUsage:\n  kayra                 start Kayra\n  kayra run \"<text>\"    run one command and exit\n  kayra actions         show recent safety decisions\n  kayra doctor          check this PC\n  kayra --version       print the version"
            );
            Ok(())
        }
        Some(other) => {
            eprintln!("Unknown command {other:?}. Try kayra --help.");
            std::process::exit(2);
        }
    }
}

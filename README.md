# Kyra

> [!IMPORTANT]
> ## ⏸️ Development is paused
>
> **The developer has paused work on Kyra (December 2026)** and doesn't plan to use it or build it
> further. No new features, fixes or releases are planned. The code stays here as it is, under the
> [MIT license](LICENSE), so you're welcome to build it, fork it or learn from it.

Kyra is a light voice and text assistant for Windows 10 and 11. It handles your PC commands
on its own in milliseconds and will hand everything else to Claude Code on your own Claude
plan. No Python, no local AI models.

> **Early version.** Kyra was rewritten in Rust, and development paused before its full Windows
> tests were done. The older
> Python version, including Linux and Omarchy support, is kept at the
> [`python-final-v22`](../../tree/python-final-v22) tag.
>
> **Kyra was called Kayra** until 24 December 2026; the Python version keeps the old name. On
> its first start, Kyra moves your Kayra settings, routines, memories and reports to the new
> name by itself. "Hey Kira", "Hey Keira" and other ways Windows mishears the name wake it too
> (`[voice] name_variants`).

## What it does (milestones 0 to 7)

Type a command at Kyra's prompt. Known commands run locally; anything else goes to Claude
Code (install it and sign in once), which can act on your PC through Kyra's tools:

| You type | Kyra does |
| --- | --- |
| `open notepad`, `close notepad`, `open youtube` | Opens and closes apps and sites |
| `set volume to 30%`, `volume up`, `mute` | Changes the volume |
| `set brightness to 50%`, `brightness down` | Changes the screen brightness |
| `snap left`, `minimize`, `maximize`, `show desktop` | Moves windows |
| `take a screenshot` | Saves one in Pictures\Screenshots |
| `set a timer for 1 minute` | Rings when it's done |
| `battery status`, `system info`, `what time is it` | Answers right away |
| `shut down my computer` | Asks first; `no` cancels, `undo` stops it within 20 seconds |
| `undo` | Puts back the last volume, brightness, window or Wi-Fi change |
| `go to sleep`, `wake up`, `stop listening`, `exit` | Kyra's own lifecycle |
| `list my tabs`, `switch to the YouTube tab`, `close the YouTube tab` | Works in your own Chrome ([setup](docs/browser.md)) |
| "when this download finishes, shut down", "every weekday at 9 open Outlook" | Saves a routine that runs on its own ([routines](docs/routines.md)) |
| "remember that my sister's name is Asha", "back up my Kyra data" | Memory and backups ([more](docs/memory-and-backups.md)) |
| "what's on my screen?", "research solid-state batteries" | Reads the window as text; writes a cited report ([screen](docs/screen-reading.md), [research](docs/research.md)) |
| "what did I miss?", "don't interrupt me" | Reads your new Windows notifications; Kyra's occasional suggestions, and turning them off ([more](docs/suggestions-and-notifications.md)) |
| "tell Ana on WhatsApp I'm running late", "who's in this meeting?" | WhatsApp Web, Gmail and Google Meet in your Chrome; messages ask first ([browser](docs/browser.md)) |
| Anything else ("open calculator and type 12 plus 5", "tell me a fun fact") | Claude answers or uses Kyra's tools; risky steps still ask you |

Say "Hey Kyra", pause, then your sentence; "stop" or Ctrl+. silences it, Ctrl+Alt+K talks
without the wake word. The orb shows what Kyra is doing (click it to talk), Alt+K opens
the command bar and Ctrl+Alt+Space the dashboard. With Open Browser Use set up,
Claude can also read pages, click, type and search in your Chrome, and work a page step by
step ([docs/browser.md](docs/browser.md)).
See [docs/roadmap.md](docs/roadmap.md).

Settings, brains (Claude, Codex, Freebuff) and voice are in `%APPDATA%\Kyra\config.toml`
([docs/configuration.md](docs/configuration.md)). Your own apps and websites go in `%APPDATA%\Kyra\catalog.toml` (same shape as
[the built-in list](crates/kyra-core/data/catalog.toml)).

## Install

No release was published before development paused, so build Kyra yourself as below.
[docs/install.md](docs/install.md) describes the installer and the portable zip that
`packaging/windows/release.ps1` can make.

## Build and run

```powershell
cargo build --release -p kyra -p kyra-ui --features kyra/gui   # gui: no console window
target\release\kyra.exe            # tray, voice, orb + typed commands
target\release\kyra.exe doctor     # check this PC
claude mcp add kyra -- C:\path\to\kyra.exe mcp   # optional: Kyra's tools in your own Claude Code
```

See [docs/windows-testing.md](docs/windows-testing.md) for the full checklist,
[docs/architecture.md](docs/architecture.md) for how it fits together, and
[AGENTS.md](AGENTS.md) if you're changing the code (with an AI or by hand).

## Repository layout

```
crates/       Rust code, one folder per crate
docs/         Architecture, Windows test checklist, update history, legacy notes
packaging/    Windows packaging: MSIX installer, portable zip, release script, development identity
.github/      Windows build workflow
```

## License

[MIT](LICENSE) © 2026 Divya Prakash.

## Roadmap

Paused. These were the milestones; what was still open is in [docs/roadmap.md](docs/roadmap.md).

0. Save and scaffold
1. Core and PC control
2. Brain (Claude Code headless) and MCP server
3. Voice (Windows speech in and out, barge-in)
4. UI (Slint dashboard, orb, command bar)
5. Browser control (main switches to Rust here)
6. Research, routines, screen reading, memory
7. Installer, updates, v2.0.0

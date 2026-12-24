# How Kayra is built

Kayra is a small Rust program for Windows 10 and 11. Known commands are handled on the PC in
milliseconds; everything else goes to Claude Code running headless on your own Claude plan.

```
 voice / typed text
        │
        ▼
 ┌─────────────┐   lifecycle words (stop, sleep, wake up, exit)
 │ kayra-router│── known PC commands ──┐
 └─────┬───────┘                        ▼
       │ anything else          ┌──────────────┐     ┌─────────────┐
       ▼                        │ kayra-policy │────▶│ kayra-hands │──▶ Windows APIs
 ┌─────────────┐  tool calls    │ ALLOW/CONFIRM│     └─────────────┘
 │ kayra-brain │───────────────▶│ /DENY, undo  │
 └─────────────┘                └──────────────┘
```

## Crates

| Crate | What it does | Status |
| --- | --- | --- |
| `crates/kayra` | `kayra.exe`: tray icon, hotkeys, typed commands, `doctor` | Milestone 1 |
| `crates/kayra-core` | State machine, event bus, config, the router → gate → hands pipeline, timers | Milestone 1 |
| `crates/kayra-router` | Lifecycle words and PC commands, matched with no model | Milestone 1 |
| `crates/kayra-policy` | Safety gate: ALLOW/CONFIRM/DENY, bound confirmations, audit ring | Milestone 1 |
| `crates/kayra-hands` | PC control on Win32, Core Audio, WMI, WinRT radios, GDI; `FakeHands` for tests | Milestone 1 |
| `crates/kayra-store` | SQLite audit log and undo log (memory, names, recipes later) | Milestone 1 |
| `crates/kayra-brain` | `Brain` trait and sentence splitter; Claude adapter in milestone 2 | Interface only |
| `crates/kayra-voice` | `WakeWord`, `SpeechIn`, `SpeechOut` traits and the speech spike | Milestone 0 spike |

Coming with later milestones: the MCP server (2), the Slint UI as `kayra-ui.exe` (4) and the
Chrome bridge server (5). Each arrives as its own crate under `crates/`.

## Where things live on your PC

| Path | What |
| --- | --- |
| `%APPDATA%\Kayra\config.toml` | Settings, hand-editable. Every field is optional. |
| `%LOCALAPPDATA%\Kayra\kayra.db` | Audit log and undo log (SQLite). No secrets. |
| `%LOCALAPPDATA%\Kayra\logs\` | Daily log files. `KAYRA_LOG=debug` for more detail. |
| `Pictures\Screenshots\` | Screenshots Kayra takes. |

## Safety rules

Ported rule for rule from the Python version (V22), Windows parts only:

- The brain never reaches the operating system. It asks; the gate decides; the hands act.
- Shut down, restart, sign out and sleep need the computer named ("shut down my computer").
  "Shut down the engine" closes Kayra. "Shut down" alone asks which you meant.
- Every CONFIRM action is bound to one fingerprint and expires after 60 seconds, so an old
  "yes" can never run something else.
- Shopping clicks (add to cart, checkout, pay) are refused outright.
- One change from V22: brightness asks only at 10% or lower, not on every change.

## Decisions

Fixed on 2026-12-24: Claude is the only brain (the `Brain` trait is ready for others), Windows
voices only, `main` switches to Rust after milestone 5, no hand gestures.

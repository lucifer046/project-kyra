# How Kyra is built

Kyra is a small Rust program for Windows 10 and 11. Known commands are handled on the PC in
milliseconds; everything else goes to Claude Code running headless on your own Claude plan.

The design leans on the AI rather than on hard-coded rules: the local router only covers fast,
safe basics, the app and website lists are data (`catalog.toml`), and anything else is Claude's
decision, made with Kyra's tools. Safety is the part that stays hard-coded on purpose.

```
 voice / typed text
        │
        ▼
 ┌─────────────┐   lifecycle words (stop, sleep, wake up, exit)
 │ kyra-router│── known PC commands ──┐
 └─────┬───────┘                        ▼
       │ anything else          ┌──────────────┐     ┌─────────────┐
       ▼                        │ kyra-policy │────▶│ kyra-hands │──▶ Windows APIs
 ┌─────────────┐  tool calls    │ ALLOW/CONFIRM│     └─────────────┘
 │ kyra-brain │───────────────▶│ /DENY, undo  │
 └─────────────┘                └──────────────┘

 Processes: kyra.exe (core, tray, voice) ◀── kyra-link (127.0.0.1) ──▶ kyra-ui.exe, kyra mcp
            kyra.exe (kyra-browser) ──▶ open-browser-use mcp ──▶ Chrome + Open Browser Use extension
```

## Crates

| Crate | What it does | Status |
| --- | --- | --- |
| `crates/kyra` | `kyra.exe`: tray icon, hotkeys, typed commands, `doctor` | Milestone 1 |
| `crates/kyra-core` | State machine, event bus, config, the router → gate → hands pipeline, timers | Milestone 1 |
| `crates/kyra-router` | Lifecycle words and PC commands, matched with no model | Milestone 1 |
| `crates/kyra-policy` | Safety gate: ALLOW/CONFIRM/DENY, bound confirmations, audit ring | Milestone 1 |
| `crates/kyra-hands` | PC control on Win32, Core Audio, WMI, WinRT radios, GDI; `FakeHands` for tests | Milestone 1 |
| `crates/kyra-store` | SQLite audit log and undo log (memory, names, recipes later) | Milestone 1 |
| `crates/kyra-brain` | `Brain` trait, Claude Code headless adapter, sentence splitter | Milestone 2 |
| `crates/kyra-mcp` | `kyra mcp`: Kyra's tools over MCP, bridged to the running core | Milestone 2 |
| `crates/kyra-link` | The local link between processes: protocol and a small client | Milestone 4 |
| `crates/kyra-ui` | `kyra-ui.exe`: orb, command bar, dashboard on Slint | Milestone 4 |
| `crates/kyra-voice` | Voice traits, the listening loop, Windows speech engines, the speech spike | Milestone 3 |
| `crates/kyra-browser` | Your own Chrome through Open Browser Use: tabs, pages, Gmail, WhatsApp Web, Meet | Milestone 5 |
| `crates/kyra-update` | Updates: GitHub releases, checksums, swapping a portable update in on start | Milestone 7 |
| `crates/kyra-routines` | Routines: the `routines.toml` format, the store, and the trigger engine | Milestone 6 |

Proactive suggestions and the notifications inbox live in `kyra-core` (`proactive.rs`,
`inbox.rs`), with the Windows reading in `kyra-hands`. Later work is listed in `roadmap.md`. A
new concern arrives as its own crate under `crates/`.

## How a question reaches Claude and comes back as an action

1. "Open calculator and type 12 plus 5" doesn't match a router pattern, so it goes to the brain.
2. `ClaudeBrain` sends it to the warm `claude -p` process (stream-json, model haiku).
3. Claude calls `mcp__kyra__open_app` and `mcp__kyra__type_text`. Claude Code runs
   `kyra.exe mcp`, which forwards each call to the running core over the loopback endpoint.
4. `Core::call_tool` maps the call to an `Action` (`crates/kyra-core/src/tools.rs`) and runs it
   through the same gate as a typed command. A confirm-level call asks you out loud; the brain
   is told to wait, and only your own "yes" runs it.
5. Claude's answer streams back and is spoken sentence by sentence.

## Where things live on your PC

| Path | What |
| --- | --- |
| `%APPDATA%\Kyra\config.toml` | Settings, hand-editable. Every field is optional. |
| `%LOCALAPPDATA%\Kyra\backups\` | Backups (`memory-and-backups.md`); the newest 10 are kept. |
| `Documents\Kyra Reports\` | Research reports, Markdown and HTML (`research.md`). |
| `%APPDATA%\Kyra\routines.toml` | Your routines, hand-editable (`routines.md`); `.bak` is the previous version. |
| `%LOCALAPPDATA%\Kyra\kyra.db` | Audit log and undo log (SQLite). No secrets. |
| `%LOCALAPPDATA%\Kyra\logs\` | Daily log files. `KYRA_LOG=debug` for more detail. |
| `%APPDATA%\Kyra\catalog.toml` | Your own apps and websites (optional, overrides the built-in list). |
| `%LOCALAPPDATA%\Kyra\brain\` | The brain's working folder and its MCP config. |
| `%LOCALAPPDATA%\Kyra\core-endpoint.json` | Port and token for `kyra mcp` to reach the running core. |
| `Pictures\Screenshots\` | Screenshots Kyra takes. |

## Safety rules

Ported rule for rule from the Python version (V22), Windows parts only:

- The brain never reaches the operating system. It asks; the gate decides; the hands act.
- Shut down, restart, sign out and sleep need the computer named ("shut down my computer").
  "Shut down the engine" closes Kyra. "Shut down" alone asks which you meant.
- Every CONFIRM action is bound to one fingerprint and expires after 60 seconds, so an old
  "yes" can never run something else.
- Shopping clicks (add to cart, checkout, pay) are refused outright.
- One change from V22: brightness asks only at 10% or lower, not on every change.

## Decisions

Fixed on 2026-12-24: Claude is the main brain; Codex, Freebuff or any CLI can be set in
`config.toml` `[brain]`, with fallbacks (see `crates/kyra-brain/README.md`). Windows
voices only, `main` switches to Rust after milestone 5, no hand gestures.

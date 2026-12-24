# Roadmap

Status of every feature in the rebuild. **Done** means written, compile-checked for Windows
and unit tested where the code is platform-independent; it still needs your Windows check
(`docs/windows-testing.md`). **Pending** means deliberately not started: the major parts
(PC control, automations, core, brain) come first.

Decisions (2026-12-24): Claude is the main brain (Codex and Freebuff can be added in config); Windows voices only; `main` switches to Rust
after milestone 5 and your Windows tests; no hand gestures.

## Done

| Feature | Where |
| --- | --- |
| Python version saved (`python-legacy`, `python-final-v22`) | git |
| Cargo workspace, Windows CI, README / AGENTS / CLAUDE | root, `.github/` |
| Safety gate: ALLOW/CONFIRM/DENY, power-target rule, bound confirmations, audit | `kayra-policy` |
| Local router: lifecycle words and fast PC basics | `kayra-router` |
| PC control: apps, sites, volume, mute, brightness, windows, media keys, hotkeys, typing, screenshots, battery, system info, lock, shutdown, restart, sign out, sleep, Wi-Fi | `kayra-hands` |
| Undo for volume, mute, brightness, window moves, closed apps, Wi-Fi, pending shutdown | `kayra-hands`, `kayra-core` |
| Timers | `kayra-core` |
| App and website catalogue as data, with user overrides | `kayra-core/data/catalog.toml` |
| Tray icon, Ctrl+. stop hotkey, typed commands, `kayra run/actions/doctor/mcp` | `kayra` |
| Audit and undo logs in SQLite | `kayra-store` |
| Brain: Claude Code headless, streaming sentences, interrupt, idle close, spoken errors | `kayra-brain` |
| Pluggable brains from config: Codex adapter, Freebuff adapter (waits for headless mode), custom CLI, fallback chain | `kayra-brain` |
| Tool catalogue for Claude (46 tools), every call through the gate | `kayra-core/src/tools.rs` |
| Kayra as an MCP server, bridged to the running core | `kayra-mcp` |
| Speech spike and dev identity packaging | `kayra-voice`, `packaging/windows/dev-identity` |
| Voice: offline wake word, Windows dictation, Windows voices, stop words (barge-in), Ctrl+. stop, push-to-talk, sleep/wake by voice, follow-up answers without the wake word | `kayra-voice`, `crates/kayra/src/voice.rs` |
| Brain warms up on the wake word | `kayra-core`, `kayra-brain` |
| Every phrase list, threshold and voice choice in config | `[voice]`, see `docs/configuration.md` |
| Slint UI: orb (click to talk, drag), command bar (Alt+K, live matches), dashboard (Home, Conversation, Actions with undo, Routines placeholder, Settings with About) | `kayra-ui` |
| Local link for the UI and MCP: commands, status, actions, read-only info, event stream | `kayra-link`, `kayra-core/src/link.rs` |
| Chrome bridge server in Rust, extension unchanged: same port, origin check, request/reply | `kayra-bridge` |
| Chrome for Claude: `browser_tabs`, `browser_page`, `browser_lookup` tools (tabs, read, click, type, scroll, site search, history, bookmarks) | `kayra-bridge/src/actions.rs`, `kayra-core/src/tools.rs` |
| Fast tab commands: list, switch, close (by name or position), close others, reopen, mute, pin, refresh, bridge status and update | `kayra-router/src/browser.rs` |
| Browser safety: risky clicks and bulk closes ask, shopping and secret fields refused, http(s) only, page text kept out of the audit log | `kayra-policy`, `kayra-core` |
| Routines: trigger plus steps in `routines.toml` (hand-editable, reloaded, backed up) | `kayra-routines` |
| Triggers: time (days or one date), app opened or closed, downloads finished, battery below, Wi-Fi joined, Kayra started, a spoken phrase | `kayra-routines/src/engine.rs`, `kayra-hands` |
| Routines from Claude (`create_routine`, `list_routines`, `run_routine`, `set_routine`, `delete_routine`); risky steps approved once when saved | `kayra-core/src/routines.rs`, `kayra-core/src/tools.rs` |
| "run morning", routine phrases, "list my routines", switch on, off and delete by voice | `kayra-core/src/routines.rs` |
| Routines page: list, run, switch on or off, open the file | `kayra-ui` |
| Memory: remember, list, forget by voice or by Claude; facts go to every brain with each question | `kayra-store`, `kayra-core/src/memory.rs` |
| Backups: back up and restore the database and your files, safety backup before a restore | `kayra-core/src/backup.rs` |
| Screen reading: UI Automation text with OCR fallback, click a control by name | `kayra-hands/src/win/screen_read.rs` |
| Research reports: Claude with web tools only, Markdown and safe HTML in Documents\Kayra Reports | `kayra-brain/src/research.rs`, `kayra-core/src/research.rs` |
| Installer: MSIX package (startup task on by default) and App Installer file; portable zip | `packaging/windows` |
| Start with Windows: package startup task or the Run key; tray switch, voice and a tool | `kayra-hands/src/win/startup.rs` |
| Updates: App Installer for MSIX; portable zip checked daily, checksum-verified, swapped in on the next start with rollback | `kayra-update`, `kayra-core/src/update.rs` |
| Page agent: Claude looks at a page as numbered elements and acts one step at a time; the element is re-checked before each action | `kayra-bridge/src/agent.rs` |
| Gmail (open an email by sender or subject), WhatsApp Web (chats, open, read, send, react, call, mute, pin, archive, mark read), Google Meet (people, captions, react, chat, pin, mic, camera, leave) | `kayra-bridge/src/sites.rs`, tools `gmail`, `whatsapp`, `google_meet` |
| Agreeing to terms, consent and declarations refused on pages; messages always ask; routines can't send | `kayra-policy`, `kayra-core/src/tools.rs` |
| Notifications inbox: "what did I miss", Claude's `notifications` tool; Windows permission asked only on your request; nothing saved | `kayra-core/src/inbox.rs`, `kayra-hands/src/win/notices.rs` |
| Proactive suggestions: battery, new messages, breaks, usual apps; offers only, readable rules, strict budget and quiet moments | `kayra-core/src/proactive.rs` |
| Saved page recipes: Claude saves a job's steps by element name; fast replay through the gate, asks at risky steps and carries on after your yes, hands back to Claude where the page changed | `kayra-core/src/recipes.rs`, tools `save_recipe`, `recipes` |
| Google Meet screen sharing: asks, opens Chrome's picker on the right kind of surface (you choose), stop, status | `kayra-bridge/src/sites.rs` |
| Release workflow on version tags; packaging checked on every push | `.github/workflows` |
| Windowed release builds (no console at sign-in), `--background` | `crates/kayra` (`gui` feature) |
| "Set up the browser extension": copies it where Chrome can load it, opens the folder | `kayra-core/src/extension.rs` |
| Coding desk: open Claude Code in a folder | `kayra-hands/src/win/apps.rs`, tool `open_coding_session` |

## Next (major)

| Feature | Milestone | Notes |
| --- | --- | --- |
| Clipboard actions ("summarise what I copied") | 2 | Tool that reads the clipboard for Claude, with the user's ask |

## Pending (not started on purpose)

- More triggers: a notification arriving, a file appearing in a folder, idle time, a calendar event.
- Answering a suggestion with a plain "yes" without the wake word (today: wake word or command bar).
- A screenshot to Claude after a yes, for what screen text can't describe.
- Memory and backups in the dashboard (today: by voice, typing or Claude).
- Research with Codex or Freebuff (today: Claude Code only).
- Learned names ("no, the other one").
- More Chrome abilities the extension already has, as general tools for Claude: WhatsApp forwarding and attachments, tab groups, downloads, video controls, form
  filling from saved details, translate, page screenshots, saved tab sets.
- Starting Chrome when it's closed, and "open it in my Work profile".
- Undo for closed tabs (today: "reopen the tab I closed").
- Chrome connection shown in the orb and dashboard.
- Dictation into any app ("start dictation").
- Wake word and sentence in one breath (needs continuous recognition).
- Coding desk: message a running Claude Code session (opening one in a folder is done).
- Codex adapter check against the real CLI (written from docs, tested with a fake).
- The v2.0.0 release itself: after your Windows tests, bump the version and push the tag (`releasing.md`).
- A certificate from a certificate authority (or Azure Trusted Signing), so installing needs no trust step.
- UI polish: Mica on Windows 11, settings editable in the window, per-row undo, keyboard navigation of command bar matches.
- Settings for hotkeys other than stop (push-to-talk, command bar, dashboard) once voice and UI exist.

## Dropped

Linux and Omarchy support, local models (LM Studio, Kokoro by default), the text emotion
engine, hand gestures. All remain on the `python-legacy` branch.

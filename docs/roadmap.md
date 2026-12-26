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
| Python version saved (`python-final-v22` tag) | git |
| Cargo workspace, Windows CI, README / AGENTS / CLAUDE | root, `.github/` |
| Safety gate: ALLOW/CONFIRM/DENY, power-target rule, bound confirmations, audit | `kyra-policy` |
| Local router: lifecycle words and fast PC basics | `kyra-router` |
| PC control: apps, sites, volume, mute, brightness, windows, media keys, hotkeys, typing, screenshots, battery, system info, lock, shutdown, restart, sign out, sleep, Wi-Fi | `kyra-hands` |
| Undo for volume, mute, brightness, window moves, closed apps, Wi-Fi, pending shutdown | `kyra-hands`, `kyra-core` |
| Timers | `kyra-core` |
| App and website catalogue as data, with user overrides | `kyra-core/data/catalog.toml` |
| Tray icon, Ctrl+. stop hotkey, typed commands, `kyra run/actions/doctor/mcp` | `kyra` |
| Audit and undo logs in SQLite | `kyra-store` |
| Brain: Claude Code headless, streaming sentences, interrupt, idle close, spoken errors | `kyra-brain` |
| Pluggable brains from config: Codex adapter, Freebuff adapter (waits for headless mode), custom CLI, fallback chain | `kyra-brain` |
| Tool catalogue for Claude (46 tools), every call through the gate | `kyra-core/src/tools.rs` |
| Kyra as an MCP server, bridged to the running core | `kyra-mcp` |
| Speech spike and dev identity packaging | `kyra-voice`, `packaging/windows/dev-identity` |
| Voice: offline wake word, Windows dictation, Windows voices, stop words (barge-in), Ctrl+. stop, push-to-talk, sleep/wake by voice, follow-up answers without the wake word | `kyra-voice`, `crates/kyra/src/voice.rs` |
| Brain warms up on the wake word | `kyra-core`, `kyra-brain` |
| Every phrase list, threshold and voice choice in config | `[voice]`, see `docs/configuration.md` |
| Slint UI: orb (click to talk, drag), command bar (Alt+K, live matches), dashboard (Home, Conversation, Actions with undo, Routines placeholder, Settings with About) | `kyra-ui` |
| Local link for the UI and MCP: commands, status, actions, read-only info, event stream | `kyra-link`, `kyra-core/src/link.rs` |
| Chrome through Open Browser Use (its CLI and Web Store extension); replaced the Kyra Bridge extension | `kyra-browser` |
| Chrome for Claude: `browser_tabs`, `browser_page`, `browser_lookup` tools (tabs, read, click, type, scroll, site search, history) | `kyra-browser/src/actions.rs`, `kyra-core/src/tools.rs` |
| Fast tab commands: list, switch, close by name, refresh, connection status | `kyra-router/src/browser.rs` |
| Browser safety: risky clicks and bulk closes ask, shopping and secret fields refused, http(s) only, page text kept out of the audit log | `kyra-policy`, `kyra-core` |
| Routines: trigger plus steps in `routines.toml` (hand-editable, reloaded, backed up) | `kyra-routines` |
| Triggers: time (days or one date), app opened or closed, downloads finished, battery below, Wi-Fi joined, Kyra started, a spoken phrase | `kyra-routines/src/engine.rs`, `kyra-hands` |
| Routines from Claude (`create_routine`, `list_routines`, `run_routine`, `set_routine`, `delete_routine`); risky steps approved once when saved | `kyra-core/src/routines.rs`, `kyra-core/src/tools.rs` |
| "run morning", routine phrases, "list my routines", switch on, off and delete by voice | `kyra-core/src/routines.rs` |
| Routines page: list, run, switch on or off, open the file | `kyra-ui` |
| Memory: remember, list, forget by voice or by Claude; facts go to every brain with each question | `kyra-store`, `kyra-core/src/memory.rs` |
| Backups: back up and restore the database and your files, safety backup before a restore | `kyra-core/src/backup.rs` |
| Screen reading: UI Automation text with OCR fallback, click a control by name | `kyra-hands/src/win/screen_read.rs` |
| Research reports: Claude with web tools only, Markdown and safe HTML in Documents\Kyra Reports | `kyra-brain/src/research.rs`, `kyra-core/src/research.rs` |
| Installer: MSIX package (startup task on by default) and App Installer file; portable zip | `packaging/windows` |
| Start with Windows: package startup task or the Run key; dashboard and tray switches, voice and a tool | `kyra-hands/src/win/startup.rs` |
| Updates: App Installer for MSIX; portable zip checked daily, checksum-verified, swapped in on the next start with rollback | `kyra-update`, `kyra-core/src/update.rs` |
| Page agent: Claude looks at a page as numbered elements and acts one step at a time; the element is re-checked before each action | `kyra-browser/src/agent.rs` |
| Gmail (open an email by sender or subject), WhatsApp Web (chats, open, read, send, react, call, mute, pin, archive, mark read), Google Meet (people, captions, react, chat, pin, mic, camera, leave) | `kyra-browser/src/sites.rs`, tools `gmail`, `whatsapp`, `google_meet` |
| Agreeing to terms, consent and declarations refused on pages; messages always ask; routines can't send | `kyra-policy`, `kyra-core/src/tools.rs` |
| Notifications inbox: "what did I miss", Claude's `notifications` tool; Windows permission asked only on your request; nothing saved | `kyra-core/src/inbox.rs`, `kyra-hands/src/win/notices.rs` |
| Proactive suggestions: battery, new messages, breaks, usual apps; offers only, readable rules, strict budget and quiet moments | `kyra-core/src/proactive.rs` |
| Saved page recipes: Claude saves a job's steps by element name; fast replay through the gate, asks at risky steps and carries on after your yes, hands back to Claude where the page changed | `kyra-core/src/recipes.rs`, tools `save_recipe`, `recipes` |
| Google Meet screen sharing: asks, opens Chrome's picker on the right kind of surface (you choose), stop, status | `kyra-browser/src/sites.rs` |
| Release workflow on version tags; packaging checked on every push | `.github/workflows` |
| Windowed release builds (no console at sign-in), `--background` | `crates/kyra` (`gui` feature) |
| "Set up the browser": runs Open Browser Use's set-up, which opens the extension's Web Store page | `kyra-core/src/browser_setup.rs` |
| Coding desk: open Claude Code in a folder | `kyra-hands/src/win/apps.rs`, tool `open_coding_session` |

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
- More Chrome abilities as general tools for Claude: WhatsApp forwarding and attachments, uploads
  and downloads, video controls, form filling from saved details, translate, page screenshots.
- Tabs by position, pin, mute, reopen, close all others, and bookmarks: the old extension did
  these; Open Browser Use has no commands for them yet.
- Starting Chrome when it's closed, and "open it in my Work profile".
- Undo for closed tabs.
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
engine, hand gestures. All remain at the `python-final-v22` tag.

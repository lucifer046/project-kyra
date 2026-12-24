# kayra-ui (kayra-ui.exe)

Kayra's windows, drawn with [Slint](https://slint.dev) (femtovg renderer, winit backend,
dark Fluent style). A separate process: it runs only while a window is open, so the core
stays light.

| Surface | Opens with | What it does |
| --- | --- | --- |
| Orb | starts with Kayra (`[ui] orb = true`) | State at a glance. Click: talk. Right-click: dashboard. Drag: move. Red dot: mic off. |
| Command bar | Alt+K | Type a command or question; live matches from the router; Esc closes. |
| Dashboard | Ctrl+Alt+Space, tray, right-click the orb | Home, Conversation, Actions, Routines (milestone 6), Settings. |

## Files

| Path | What |
| --- | --- |
| `ui/theme.slint` | Design tokens (ported from V22 `tokens.py`): warm graphite, one amber accent, muted status colours, motion that follows Windows' animation setting |
| `ui/orb.slint` | `Orb` component and the floating `OrbWindow` |
| `ui/bar.slint` | `CommandBar` |
| `ui/dashboard.slint` | `Dashboard` with its five pages, `ChatLine`, `ActionItem` |
| `ui/app.slint` | What Rust sees |
| `src/app.rs` | Windows: windows, callbacks, the link thread (events in, requests out) |
| `src/model.rs` | Platform-independent: reads `[ui]`/`[hotkeys]` from config.toml, formatting; tested anywhere |
| `build.rs` | Compiles the .slint files for Windows targets; embeds a DPI-aware manifest |

## Rules

- Colours, sizes and durations come from `Theme`; never write a literal colour in a view.
- The UI never links the core: it talks over `kayra-link` only (commands, status, actions,
  read-only info, push-to-talk, event stream).
- Slint UI objects live on the main thread; the link thread updates them with
  `upgrade_in_event_loop`.
- Licence: Slint's royalty-free licence, which asks for the "Made with Slint" credit; it is
  in Settings > About (`AboutSlint`).

Pending: Mica backdrop on Windows 11, editing settings in the window (today: opens
config.toml), per-row undo, keyboard navigation of the command bar's matches.

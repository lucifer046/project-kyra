# kayra-hands

Everything that touches the PC. Implements `Hands::execute(&Action) -> Outcome` and
`Hands::undo(&UndoOp)`. Never decides whether an action is allowed; the core's gate already did.

## Layout

| Path | What |
| --- | --- |
| `src/lib.rs` | `Hands` trait (`execute`, `undo`, `sense` for routine triggers), `Outcome`, `UndoOp`, `native(catalogue)` |
| `src/apps.rs` | `AppEntry` (from `catalog.toml`), alias lookup, fuzzy `best_match` |
| `src/fake.rs` | `FakeHands` for tests and non-Windows builds |
| `src/win/mod.rs` | Dispatch table: action key → Windows function |
| `src/win/apps.rs` | Open via ShellExecute + Start menu index; close via WM_CLOSE |
| `src/win/audio.rs` | Core Audio volume and mute |
| `src/win/display.rs` | Brightness: WMI, then DDC/CI |
| `src/win/windows_ctl.rs` | Snap, minimise, maximise, restore, close; "current window" logic |
| `src/win/input.rs` | SendInput: media keys, hotkeys, Unicode typing |
| `src/win/screen.rs` | GDI screenshot to PNG; `grab` for OCR |
| `src/win/screen_read.rs` | "What's on my screen": UI Automation text, Windows OCR fallback; click a control by name |
| `src/win/notices.rs` | Windows notifications for the inbox (asks permission only when you asked), and presence: idle time and Focus / full screen |
| `src/win/startup.rs` | Start with Windows: the package's startup task, or the Run key for portable and development builds |
| `src/win/power.rs` | Lock, shutdown/restart (20 s grace, undoable), sign out, sleep |
| `src/win/radio.rs` | Wi-Fi via WinRT radios |
| `src/win/info.rs` | Battery, CPU, memory, uptime |

## Add a capability

1. Pick an action key (`domain.verb`) and add a match arm in `src/win/mod.rs`.
2. Write the Windows function in the right `src/win/*.rs` file. Return a short spoken sentence.
3. If it can be put back, return `Outcome::undoable(result, UndoOp::...)` and handle the undo.
4. Expose it: a tool in `kayra-core/src/tools.rs` (so Claude can use it) and, only if it is a
   fast basic, a router pattern.
5. Every `unsafe` block gets a `// SAFETY:` line.

Only compile-checked in the cloud; test new Windows code on a PC (`docs/windows-testing.md`).

# kayra (kayra.exe)

The always-running program: tray icon, global hotkey (Ctrl+. to stop), typed commands in the
console, and the subcommands `run`, `actions`, `doctor`, `mcp`, `--version`.

| File | What |
| --- | --- |
| `src/main.rs` | Start-up, logging, brain and core wiring, tool endpoint, console, subcommands |
| `src/tray.rs` | Windows only: tray menu, hotkeys, message loop, timer notification, single instance |
| `src/doctor.rs` | Health check, including one real Claude test turn |
| `build.rs` | Embeds the manifest (DPI aware, UTF-8, long paths) |

On non-Windows it runs the console with `FakeHands`, for development only.

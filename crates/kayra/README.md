# kayra (kayra.exe)

The always-running program: tray icon, voice, global hotkeys (Ctrl+. stop, Ctrl+Alt+K
push-to-talk), typed commands in the console, and the subcommands `run`, `actions`, `doctor`, `mcp`, `--version`.

| File | What |
| --- | --- |
| `src/main.rs` | Start-up, logging, brain and core wiring, tool endpoint, console, subcommands |
| `src/tray.rs` | Windows only: tray menu, hotkeys, message loop, timer notification, single instance |
| `src/voice.rs` | Windows only: voice thread (listening loop) and speaker thread |
| `src/doctor.rs` | Health check, including one real Claude test turn |
| `build.rs` | Embeds the manifest (DPI aware, UTF-8, long paths); the release one when `KAYRA_PACKAGING=release` |

Feature `gui` (release packages): a windowed program, so nothing flashes up at sign-in;
subcommands attach to the terminal that started them, and `console = true` in config.toml opens a
console for typed commands. `kayra --background` is how Windows starts it at sign-in. On start, a
portable Kayra first applies a downloaded update (`kayra-update`) and restarts itself; then it
refreshes its copy of the Chrome extension, and checks for updates three minutes later and daily.

On non-Windows it runs the console with `FakeHands`, for development only.

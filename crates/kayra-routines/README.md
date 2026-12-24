# kayra-routines

Routines: a trigger plus steps, kept in `%APPDATA%\Kayra\routines.toml`. Pure data and logic,
no Windows code, so everything here is tested on any OS. The user-facing format is in
[`docs/routines.md`](../../docs/routines.md).

| File | What |
| --- | --- |
| `src/model.rs` | `Routine`, `Trigger`, `Step` (the TOML format), validation, spoken descriptions |
| `src/store.rs` | `RoutineStore`: load, reload on edit, save atomically with a `.bak`; never overwrites a broken file |
| `src/schedule.rs` | `next_due` for time triggers (every day, some days, one date) |
| `src/engine.rs` | `Engine::tick(routines, now, snapshot)`: which routines fire; `Engine::needs` says what to read |
| `src/probe.rs` | Process list (sysinfo) and partial files in Downloads; battery and Wi-Fi are read by `kayra-hands` |

Every trigger fires on a change, never repeatedly while a condition holds: a time when it
comes, an app when it opens or closes (having been seen in the other state), downloads after
15 quiet seconds, the battery when it drops below the level while not charging (re-armed by
charging), a Wi-Fi network when you join it, `startup` once per run, `phrase` when said.

Where the rest lives:

- Running steps through the safety gate, saving from the brain, phrases and "run <name>":
  `crates/kayra-core/src/routines.rs`.
- The brain's tools (`create_routine`, `list_routines`, `run_routine`, `set_routine`,
  `delete_routine`): `crates/kayra-core/src/tools.rs`.
- Reading the PC (`Hands::sense`): `crates/kayra-hands` (`sense_portable`, and battery and
  Wi-Fi in `src/win`).
- The Routines page: `crates/kayra-ui` over the `routines` and `routine` link ops.

## Adding a trigger

1. A variant in `Trigger` (+ `validated`, `describe`), state and a match arm in
   `Engine::check`, and a flag in `Needs` if it reads the PC. Tests in `engine.rs`.
2. If it reads the PC: a field in `Snapshot`, filled by `Hands::sense` (portable part here,
   Windows part in `kayra-hands/src/win`).
3. The kind in `create_routine`'s schema and `routine_from_args` (`kayra-core/src/tools.rs`).
4. A row in `docs/routines.md`.

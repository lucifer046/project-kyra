# kayra-core

The request path and Kayra's state.

```
Core::handle(text, source)
  → pending confirmation? read yes/no first
  → Router::route
      Lifecycle → state machine (sleep, wake, mic, quit with confirmation)
      Action    → gate (classify) → run (hands on a blocking thread, or core for timers/time)
      Undo      → last UndoOp from the store → hands.undo
      Brain     → Brain::turn, sentences emitted as Event::Said
Core::call_tool(name, args)  (from kayra mcp)
  → tools::to_action → the same gate
routines::routine_loop  (every 5 s)
  → Hands::sense (only what triggers need) → Engine::tick → execute_routine → the same gate
proactive::proactive_loop  (every 30 s)
  → battery, presence, unmentioned notifications, usual apps → Engine::tick → announce + offer
  → your "yes" runs the offer through Core::handle (the same gate)
```

| File | What |
| --- | --- |
| `src/lib.rs` | `Core`, `Reply`, `Source`, confirmation prompts, audit |
| `src/tools.rs` | The tool catalogue Claude sees, and the tool → `Action` mapping |
| `src/catalog.rs` + `data/catalog.toml` | Apps and websites as data; user overrides in `%APPDATA%\Kayra\catalog.toml` |
| `src/config.rs` | `config.toml` (every field optional) and file locations |
| `src/events.rs` | `State` and `Event` on a broadcast bus |
| `src/timers.rs` | Countdown timers |
| `src/memory.rs` | Remembered facts: remember, list, forget; facts go to the brain with every question |
| `src/backup.rs` | Backups of the database and your files, and restoring them |
| `src/research.rs` | Research reports in the background: save as Markdown and safe HTML, open, announce |
| `src/routines.rs` | Running routines, saving them from the brain (risky steps approved once), routine phrases and commands |
| `src/inbox.rs` | "What did I miss": Windows notifications, new since you last asked (this run only, never on disk) |
| `src/recipes.rs` | Saved page recipes in `recipes.toml`: save (checked against the gate), list, replay step by step through the gate, resume after a yes |
| `src/proactive.rs` | Proactive suggestions: the rule engine, the 30-second loop, offers and your yes or no |
| `src/link.rs` | The local link server for the UI and `kayra mcp` |
| `src/tests.rs` | End-to-end tests with `FakeHands` and `NoBrain` |

Voice input (`Source::Voice`) is ignored while asleep except wake/quit; typed input always runs.

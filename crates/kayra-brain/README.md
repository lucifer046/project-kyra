# kayra-brain

The brain interface and the Claude Code adapter.

| Item | Use |
| --- | --- |
| `Brain` trait | `turn(request, events)` streams `BrainEvent::Sentence`, `ToolUse`, `Done`; `interrupt()` stops it. |
| `ClaudeBrain` | Warm `claude -p` on stream-json in `%LOCALAPPDATA%\Kayra\brain`, built-in tools off, only `mcp__kayra` tools. |
| `claude_args` | All CLI flags in one place. Checked against the Claude Code CLI reference on 2026-12-24. |
| `parse_line` | stream-json line → `StreamLine`; unknown lines are ignored, never errors. |
| `SentenceSplitter` | Streams text into speakable sentences. |
| `NoBrain` | Placeholder used by tests and by `kayra mcp` when Kayra isn't running. |
| `BrainError::spoken()` | What Kayra says for missing CLI, offline, limit, crash. |

Tools are not defined here. Claude reaches the PC only through `kayra mcp`
(`crates/kayra-mcp`), which forwards to the core's gate.

Pending: web brain (Sonnet with WebSearch/WebFetch, milestone 6), page brain (milestone 5),
Freebuff/Gemini adapters (not planned while Claude is the only brain).

Tests run a fake `claude` shell script on Linux/macOS (`fake_claude_turn_streams_sentences`).

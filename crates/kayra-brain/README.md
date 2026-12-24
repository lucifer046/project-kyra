# kayra-brain

Kayra's brains: one `Brain` trait, several adapters, chosen in `config.toml`.

| Brain | Adapter | Status |
| --- | --- | --- |
| `claude` (default) | `ClaudeBrain`: warm `claude -p` on stream-json, built-in tools off, only Kayra's MCP tools | Working; tested with a fake CLI |
| `codex` | `CodexBrain`: `codex exec --json --ephemeral --sandbox read-only`, Kayra's tools via `-c mcp_servers.kayra...` | Written from the docs; needs a real-CLI check |
| `freebuff` | `FreebuffBrain`: probes `freebuff --help`, switches on when a print/headless flag appears | Waiting on Freebuff |
| any CLI | `CustomCliBrain` from `[[brain.custom]]`: prompt in, text out, no tools | Working |

```toml
# %APPDATA%\Kayra\config.toml
[brain]
primary = "claude"
fallbacks = ["codex"]      # used when the one before is missing, unsupported or at its limit

[brain.claude]
model = "haiku"

[brain.codex]
model = ""                 # empty: Codex's own default
```

## Research

`research.rs` is not a `Brain`: it's one Claude Code run in print mode with only the web tools
(`--tools WebSearch,WebFetch`), on `[research] model` (Sonnet by default), that returns a cited
Markdown report. `ClaudeResearcher` implements the `Researcher` trait; the core saves and opens
the report (`kayra-core/src/research.rs`). Flags are in `research_args`, the instructions in
`RESEARCH_PROMPT`.

Every brain also gets the facts the user asked Kayra to remember (`TurnRequest::memory`,
`memory_block`): Claude when they change, CLI brains in every prompt.

## Pieces

| Item | Use |
| --- | --- |
| `Brain` trait | `turn` streams `Sentence`/`ToolUse`/`Done`; `interrupt`, `maintain` (every minute), `warm` (on wake word) |
| `build_brain(settings, ctx)` | Builds the primary, or a `FallbackBrain` chain |
| `claude_args`, `codex_args` | All CLI flags for each brain, in one place each |
| `parse_line`, `parse_codex_line` | Stream parsers; unknown events are ignored |
| `SentenceSplitter` | Streamed text into speakable sentences |
| `BrainError::spoken()` | What Kayra says for missing, offline, limit, unsupported, crash |

## Add a brain

1. New module `src/<name>.rs` implementing `Brain`. Copy `codex.rs` for a CLI that runs once
   per turn, or `claude.rs` for a warm streaming process.
2. Settings and one arm in `build_one` in `src/registry.rs`.
3. Tests: flag builder, line parser, and a fake-CLI turn (`#[cfg(unix)]` shell script).
4. A brain acts on the PC only through Kayra's MCP server (`kayra mcp`), never directly.

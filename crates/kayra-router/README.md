# kayra-router

The local router: answers lifecycle words and common PC commands in microseconds with no
model and no network. Anything it doesn't recognise returns `Route::Brain(text)` for Claude.

Keep it small. It exists for speed and offline basics, not to understand everything. When a
phrase is ambiguous, prefer `Route::Brain` (Claude decides) over adding a fragile pattern.

## Public API

| Item | Use |
| --- | --- |
| `Router::new(alias, sites)` | `alias` is the assistant's name; `sites` come from `catalog.toml`. |
| `Router::route(text) -> Route` | `Empty`, `Lifecycle`, `Undo`, `Action`, `Clarify(question)`, `Brain(text)`. |
| `Router::suggestions(prefix)` | Matches for the command bar. |
| `SiteEntry` | One website from the catalogue. |

## Files

- `src/lifecycle.rs`: stop, stop listening, sleep, wake, exit phrase tables (ported from V22,
  disjoint, tested). Matched before anything else.
- `src/commands.rs`: hand-written patterns for volume, brightness, windows, media, timers,
  info, power, Wi-Fi, keyboard, open/close.
- `src/normalize.rs`: cleaning, filler stripping, number words.

## Add a command

1. Decide whether it is a fast basic. If Claude can do it with an existing tool, don't add it.
2. Add the pattern in `src/commands.rs`, returning an `Action` the hands already handle.
3. Add a test in the same file's `tests` module.

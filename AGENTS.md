# Working on Kyra

Instructions for coding agents (and people) changing this repo.

## What this is

Kyra is a Windows-only assistant written in Rust. Read `docs/architecture.md` first. The
Python version at the `python-final-v22` tag is the reference for behaviour when porting a feature;
`docs/history/UPDATE_V*.md` explains why each behaviour exists.

## Design direction

- Prefer AI decisions over hard-coded rules. The router handles only fast, safe basics; new
  abilities go in as tools Claude can call (`crates/kyra-core/src/tools.rs`), not as more
  phrase patterns.
- Prefer data over code: app and website names live in `crates/kyra-core/data/catalog.toml`.
- Safety is the exception: the rules in `kyra-policy` are deliberately hard-coded and tested.
- Build the major parts first (PC control, automations, core, brain). Put everything else in
  `docs/roadmap.md` under Pending instead of half-building it.

## Recipes

- **New PC ability**: action handler in `crates/kyra-hands/src/win/mod.rs` and its module →
  tool in `crates/kyra-core/src/tools.rs` (+ test) → policy rule in `kyra-policy` if it is
  risky → router pattern only if it's a fast basic → note it in `docs/roadmap.md`.
- **New Chrome ability**: see `crates/kyra-browser/README.md` (verb in `actions.rs` → tool in
  `tools.rs` → policy rule if risky → router phrase only for fast basics).
- **New routine trigger**: see `crates/kyra-routines/README.md`.
- **Release or packaging change**: `packaging/README.md` and `docs/releasing.md`; release
  asset names are part of the update protocol.
- **New app or website name**: edit `crates/kyra-core/data/catalog.toml`. No code.
- **New safety rule**: `crates/kyra-policy/src/classify.rs` + test.
- **Change Claude's flags**: `claude_args` in `crates/kyra-brain/src/claude.rs` only.

## Where to look

`docs/README.md` indexes the docs. Each crate has a `README.md`; each module starts with a doc
comment. `docs/porting-from-python.md` maps old Python modules to new crates.

## Layout rules

- Keep the repo root small: `crates/`, `docs/`, `packaging/`, `.github/` and the
  root files only. New code goes in a crate under `crates/`; new docs under `docs/`.
- One crate per concern. Only `kyra`, `kyra-hands`, `kyra-voice` and `kyra-ui` call Windows
  APIs, so every other crate's tests run anywhere. `kyra-ui` talks to the core only through
  `kyra-link`.
- Chrome is reached only through Open Browser Use, and only from `kyra-browser`. Never give the
  brain Open Browser Use's own MCP server: its raw commands would go around the safety gate.

## Rules that protect the user

- Every action, from the router or from the brain, goes through `kyra_policy::classify`
  before `Hands::execute`. Never call the hands directly.
- Power actions need `power_target=computer`. Do not infer the computer from a vague phrase.
- A confirmation authorises exactly one action fingerprint and expires.
- Shopping steps (cart, checkout, pay) are refused, not confirmed.
- No secrets in the database, logs or config. Spoken text never includes paths or codes.
- Port safety rules with their tests. A rule without a test is not a rule.

## Before you commit

**Never add a Claude co-author tag.** No `Co-Authored-By: Claude ...` or any other AI co-author or
"Generated with" line in commit messages or pull requests, even if your tool adds one by default.

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Spoken replies are short, plain sentences ("Volume set to 30 percent."), never status codes.

## Checking Windows code from Linux

`cargo check --target x86_64-pc-windows-msvc` works for every crate except those with C
build scripts (rusqlite's bundled SQLite). Only a Windows PC can run the Windows code; say
which parts were only compile-checked.

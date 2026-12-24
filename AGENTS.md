# Working on Kayra

Instructions for coding agents (and people) changing this repo.

## What this is

Kayra is a Windows-only assistant written in Rust. Read `docs/architecture.md` first. The
Python version on `python-legacy` is the reference for behaviour when porting a feature;
`docs/history/UPDATE_V*.md` explains why each behaviour exists.

## Layout rules

- Keep the repo root small: `crates/`, `extension/`, `docs/`, `packaging/`, `.github/` and the
  root files only. New code goes in a crate under `crates/`; new docs under `docs/`.
- One crate per concern. Crates other than `kayra` and `kayra-hands` must not call Windows
  APIs, so their tests run anywhere.
- `extension/kayra-bridge/` keeps its WebSocket protocol (port 17893, origin check)
  unchanged; the Rust server adapts to it, not the other way round.

## Rules that protect the user

- Every action, from the router or from the brain, goes through `kayra_policy::classify`
  before `Hands::execute`. Never call the hands directly.
- Power actions need `power_target=computer`. Do not infer the computer from a vague phrase.
- A confirmation authorises exactly one action fingerprint and expires.
- Shopping steps (cart, checkout, pay) are refused, not confirmed.
- No secrets in the database, logs or config. Spoken text never includes paths or codes.
- Port safety rules with their tests. A rule without a test is not a rule.

## Before you commit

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

# kayra-policy

The safety gate. Decides ALLOW, CONFIRM or DENY for every action before anything touches the
PC. Pure Rust: no I/O, no Windows, no model. Fully unit tested on any OS.

## Public API

| Item | Use |
| --- | --- |
| `Action` | One structured intent: `domain`, `verb`, `target`, `params`, `confidence`. `key()` is `"domain.verb"`. |
| `classify(&Action) -> Verdict` | The policy. `Verdict { risk, reason }`; the reason is spoken on DENY. |
| `Confirmations` | Holds one pending CONFIRM action, bound by fingerprint, expiring after a TTL. |
| `read_confirmation_reply` | Exact-match yes/no reader ("yes and open chrome" is not a yes). |
| `resolve_power_target` | Computer vs Kayra vs ambiguous, whole words only. |
| `classify_shell`, `is_protected_path` | Shell rule (no shell tool exists today; kept for any future one). |
| `AuditRing` | Fixed-size in-memory log of decisions. |
| `ActionResult`, `Status` | What executors return; `message` is spoken. |

## Change it safely

- Add a CONFIRM or DENY rule to the lists in `src/classify.rs`, with a test in the same file.
- Never loosen the power-target gate or the confirmation binding.
- Rules came from the Python V22 `automation/policy.py`; `docs/history/` explains why each exists.

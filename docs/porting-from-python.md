# Porting map: Python V22 → Rust

Where each part of the Python version (`python-final-v22` tag, `src/kayra/`; the Python version was called Kayra) lives now.
Use the Python file as the behaviour reference when porting; the update notes in
`docs/history/` explain why behaviours exist.

| Python (V22) | Rust | Status |
| --- | --- | --- |
| `automation/policy.py` | `crates/kyra-policy` | Ported (Windows rules) |
| `core/voice_control.py` (lifecycle phrase tables) | `crates/kyra-router/src/lifecycle.rs` | Ported |
| DMM intent model, `intelligence/provider_router.py` | `kyra-router` for basics; everything else to Claude | Replaced |
| `intelligence/llm_engine.py` | `crates/kyra-brain` (Claude Code headless) | Replaced |
| `automation/windows.py`, `automation/common.py` (PC control) | `crates/kyra-hands/src/win` | Core set ported |
| `automation/targets.py` (app names) | `crates/kyra-core/data/catalog.toml` + Start menu fuzzy match | Ported as data |
| `ai/research*.py` (deep research) | `kyra-brain/src/research.rs` + `kyra-core/src/research.rs` | Done (one Claude run with web tools) |
| memory, backups | `kyra-store` memory table, `kyra-core/src/memory.rs`, `backup.rs` | Done (learned names pending) |
| screen OCR / vision | `kyra-hands/src/win/screen_read.rs` (UI Automation + Windows OCR) | Done (screenshot to Claude pending) |
| `automation/workflows.py` (automations, modes) | `crates/kyra-routines` + `kyra-core/src/routines.rs` | Done (routines and triggers) |
| `automation/browser_bridge.py` | `crates/kyra-browser` (through Open Browser Use) | Done |
| `automation/web_macros.py`, `page_agent.py` | Claude with the `browser_*` tools; per-site macros and the page agent | Pending |
| `services/deep_research.py` | Web brain (milestone 6) | Pending |
| `services/proactive_agent.py`, `intelligence/proactive_presence.py` | Milestone 6 | Done: `kyra-core/src/proactive.rs` (same principle: rules decide, no model call per tick) |
| `input/speech_to_text.py`, `stt_backend.py` | `crates/kyra-voice` traits | Spike only |
| `output/text_to_speech.py`, `tts_device.py` (Kokoro) | Windows voices (milestone 3) | Pending |
| `input/transcript_repair.py` | Claude repairs; learned names later | Pending |
| `intelligence/emotion_engine.py` | — | Dropped |
| `input/gesture/` | — | Dropped |
| `automation/linux*.py`, Omarchy widget, share picker | — | Dropped |
| `ui/` (PySide6) | `kyra-ui` on Slint (milestone 4) | Pending |
| `automation/diagnostics.py` | `kyra doctor` | Basics done |

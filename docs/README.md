# Kayra docs

| Doc | Read it when |
| --- | --- |
| [suggestions-and-notifications.md](suggestions-and-notifications.md) | You want "what did I miss", or to change or stop Kayra's suggestions |
| [install.md](install.md) | You're installing Kayra (installer or portable), or want to know how it updates |
| [releasing.md](releasing.md) | You're publishing a new version |
| [architecture.md](architecture.md) | You need the big picture: crates, data flow, safety rules, file locations |
| [roadmap.md](roadmap.md) | You want to know what's done, next and pending |
| [configuration.md](configuration.md) | You want to change hotkeys, brains, voice, apps or websites |
| [memory-and-backups.md](memory-and-backups.md) | You want Kayra to remember things, or to back up and restore its data |
| [research.md](research.md) | You want a researched, cited report on a topic |
| [screen-reading.md](screen-reading.md) | You want Kayra to read or click things in the window you're using |
| [routines.md](routines.md) | You want Kayra to do things on its own: at a time, when something happens, on a phrase |
| [browser.md](browser.md) | You're setting up Kayra in Chrome, or want to know what it can do there |
| [windows-testing.md](windows-testing.md) | You're testing a milestone on a Windows PC |
| [porting-from-python.md](porting-from-python.md) | You're porting a feature from the Python version |
| [history/](history/) | You need to know why a behaviour exists (Python update notes V1–V22) |
| [legacy/](legacy/) | You're porting more Chrome abilities from Python (old bridge notes) |

Each crate also has its own `README.md` under `crates/<name>/`, and every module starts with a
doc comment explaining its job. `AGENTS.md` at the repo root has the rules for changing code.

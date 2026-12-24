# Routines

A routine is a trigger plus steps that Kayra runs on its own. The easy way to make one is to
ask:

- "When this download finishes, shut down."
- "Every weekday at 9, open Outlook and Teams and tell me my battery."
- "In 20 minutes, remind me to stretch."
- "When my battery drops below 20 percent, lower the brightness to 40."
- "When I say good night, mute the sound and lock the computer."
- "When Photoshop closes, turn the volume back up."

Claude turns the sentence into a routine and saves it. You can then say "list my routines",
"run morning", "turn off the morning routine", "turn on the morning routine" or "delete the
morning routine", or use the Routines page in the dashboard (run, switch on and off).

## Safety

Every step goes through the same safety gate as a spoken command.

- **Risky steps are approved once, when you save.** "When this download finishes, shut down"
  asks "Save the routine ..., when the downloads finish? When it runs it will shut down the
  computer without asking again. Should I go ahead?" Your yes is stored with the routine
  (`approved`), for exactly those actions. A shutdown still gives you 20 seconds to say "undo".
- **Anything else risky asks when it runs**, like any other command: for example a step you
  added to the file by hand, or something Claude decides during an `ask` step.
- **Refused steps can't be saved** (a shopping click, a password field), and a refused step
  that slips into the file is skipped and said out loud.
- When Claude (which reads pages and mail) asks to run a routine that has approved risky
  steps, or to delete a routine, Kayra asks you first. When you ask, it just happens.

## The file

`%APPDATA%\Kayra\routines.toml`. Kayra writes it when you save a routine, and reloads it
within a few seconds when you edit it. The previous version is kept as `routines.toml.bak`.
If the file has a mistake, Kayra runs none of its routines, says so on the Routines page and
in `list my routines`, and won't overwrite it until it's fixed.

```toml
[[routine]]
name = "Morning"
trigger = { kind = "time", at = "09:00", days = ["mon", "tue", "wed", "thu", "fri"] }

[[routine.steps]]
kind = "command"            # as if you typed it
text = "open outlook"

[[routine.steps]]
kind = "action"             # a Kayra tool call, as Claude makes it
tool = "set_volume"
args = { level = 30 }

[[routine.steps]]
kind = "ask"                # a question for Claude when it runs
text = "Give me one motivating sentence for a Monday."

[[routine]]
name = "Shut down after the download"
once = true                 # deleted after it runs
trigger = { kind = "download_finished" }
approved = ["system.shutdown|computer|power_target=computer"]
steps = [{ kind = "action", tool = "power", args = { command = "shutdown" } }]
```

### Triggers

| `kind` | Fields | Fires |
| --- | --- | --- |
| `time` | `at` = "HH:MM" (24-hour); `days` = mon..sun (empty: every day); or `date` = "YYYY-MM-DD" | At that time. A time already past today waits for the next matching day |
| `app_opened` | `app` | When the app starts (it must have been closed at Kayra's last look) |
| `app_closed` | `app` | When the app closes (it must have been seen running) |
| `download_finished` | | When the Downloads folder has had no partial files (`.crdownload`, `.part`, `.tmp`, ...) for 15 seconds, after having some |
| `battery_below` | `percent` (1-99) | When the battery drops below it while not charging; again only after charging or going back up |
| `wifi_joined` | `ssid` | When the PC joins that Wi-Fi network |
| `startup` | | When Kayra starts |
| `phrase` | `phrase` | When you say exactly that (fillers like "hey Kayra" are ignored) |

Apps are matched by the process names in `catalog.toml` (`processes`), or by the name without
spaces ("Photoshop" matches `photoshop.exe`). Triggers are checked every 5 seconds; only what
an enabled routine needs is read, so routines you don't have cost nothing.

### Steps

| `kind` | Fields | Does |
| --- | --- | --- |
| `action` | `tool`, `args` | One Kayra tool call (the names in `crates/kayra-core/src/tools.rs`, e.g. `open_app`, `set_volume`, `power`, `browser_tabs`). Routine tools can't be used inside a routine |
| `command` | `text` | The sentence as if you typed it: known commands run locally, anything else goes to Claude |
| `ask` | `text` | A question for Claude; the answer is spoken |
| `say` | `text` | Kayra says it |
| `wait` | `seconds` (up to 3600) | A pause |

Other fields: `enabled` (default true), `once` (delete after running), `approved` (written by
Kayra when you said yes; editing it by hand is your call), `created`.

## Not yet

Kayra must be running for routines to run (starting with Windows comes with the installer in
milestone 7). Triggers on a notification, a file appearing in a folder, idle time, or a
calendar event are pending; see `roadmap.md`.

# Configuration

Kyra reads two optional files. Both are plain TOML; every field is optional and anything you
leave out keeps its default. A mistake in either file is reported once at start-up and Kyra
carries on with defaults.

## `%APPDATA%\Kyra\config.toml`

Kyra writes this file with all defaults the first time it starts. The full set of fields:

```toml
assistant_name = "Kyra"      # rename the assistant; lifecycle words and the power rule follow
confirm_seconds = 60          # how long a "should I go ahead?" stays answerable
console = false               # installed Kyra: open a console for typed commands too (Alt+K is the command bar)

[hotkeys]
push_to_talk = "Ctrl+Alt+K"   # talk without the wake word
stop = "Ctrl+Period"          # stop Kyra talking, from any app
command_bar = "Alt+K"         # milestone 4
dashboard = "Ctrl+Alt+Space"  # milestone 4

[ui]
orb = true                    # show the floating orb when Kyra starts

[browser]
enabled = true                # work in Chrome (docs/browser.md)
command = ""                  # path of open-browser-use.exe; empty = find npm's
profile = ""                  # Chrome profile ("Profile 1" or its name); empty = last connected
timeout_seconds = 15          # how long to wait for Chrome to answer one step

[suggestions]                 # docs/suggestions-and-notifications.md
enabled = true
max_per_day = 6
quiet_from = "22:30"          # no suggestions from here...
quiet_until = "08:00"         # ...until here
battery_percent = 15          # 0 turns the battery one off
break_minutes = 90            # 0 turns breaks off
messages = true               # mention new notifications
habits = true                 # offer an app you usually open around now

[updates]
enabled = true                # check GitHub for a newer Kyra (docs/install.md)
prerelease = false            # also take betas
repo = "lucifer046/project-kyra"

[research]
model = "sonnet"              # research reports (docs/research.md)
minutes = 20                  # a report stops after this long
folder = ""                   # empty: Documents\Kyra Reports

[brain]
primary = "claude"            # claude | codex | freebuff | a [[brain.custom]] name
fallbacks = []                # e.g. ["codex"]: used when the one before is missing or at its limit

[brain.claude]
model = "haiku"
# exe = 'C:\path\to\claude.exe'   # only if it isn't on PATH

[brain.codex]
model = ""                    # empty: Codex's own default

# [[brain.custom]]            # any CLI that prints an answer (talk only, no PC tools)
# name = "mytool"
# command = "mytool"
# args = ["--print", "{prompt}"]

[voice]
enabled = true
language = ""                 # e.g. "en-IN" or "hi-IN"; empty: Windows' speech language
wake_words = ["hey kyra", "kyra", "okay kyra", "hi kyra"]
# Misheard forms of the name: each one also works wherever a phrase says "kyra" (wake, stop,
# wake up), and at the start of a sentence ("Kira, open notepad"). Remove one that wakes
# Kyra by mistake; add one Windows keeps hearing instead.
name_variants = ["kira", "keira", "kiera", "kyrah", "kiara", "keera", "kaira", "kayra", "kara", "cara"]
stop_words = ["stop", "kyra stop", "wait", "cancel", "stop talking", "be quiet"]
wake_up_words = ["wake up", "kyra wake up", "wake up kyra", "hey kyra wake up"]
wake_confidence = 0.45        # 0..1; raise it if Kyra wakes by mistake
stop_confidence = 0.8         # 0..1; while Kyra talks, so its own voice doesn't stop it
end_silence_ms = 800          # pause that ends your sentence
sentence_start_seconds = 6    # how long Kyra waits for you to start after the wake word
voice = ""                    # part of a Windows voice name, e.g. "Heera"; empty: default
rate = 1.0                    # 0.5 to 2.0
follow_up = true              # after a question, listen for the answer without the wake word
```

Key names for hotkeys follow the `global-hotkey` crate: `Ctrl`, `Alt`, `Shift`, `Super`, then a
key such as `K`, `Period`, `Space`, `F5`.

## `%APPDATA%\Kyra\routines.toml`

Your routines. Kyra writes it when you save one and reloads it when you edit it. The format,
triggers and steps are in [routines.md](routines.md).

## `%APPDATA%\Kyra\recipes.toml`

Saved page recipes ([browser.md](browser.md#saved-recipes)). Claude writes it; you can edit or
delete entries by hand:

```toml
[[recipe]]
name = "timesheet"
site = "timesheets.example.com"
goal = "Fill in 8 hours and submit"
start_url = "https://timesheets.example.com/week"

[[recipe.steps]]
op = "type"            # click, type, select, check, uncheck, press, scroll
name = "Hours"         # the element's name on the page
text = "8"

[[recipe.steps]]
op = "click"
name = "Submit timesheet"
```

## `%APPDATA%\Kyra\catalog.toml`

Your own apps and websites, checked before the built-in list in
[`crates/kyra-core/data/catalog.toml`](../crates/kyra-core/data/catalog.toml), so you can add
or override names without rebuilding:

```toml
[[app]]
names = ["obs", "obs studio"]
display = "OBS Studio"
launch = 'C:\Program Files\obs-studio\bin\64bit\obs64.exe'
processes = ["obs64.exe"]

[[site]]
names = ["iitm portal", "my course portal"]
url = "https://example.edu"
```

Apps not listed anywhere are still found by fuzzy search of the Start menu, and anything the
router doesn't understand goes to the brain.

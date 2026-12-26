# Testing on your Windows PC

The cloud computer that wrote this code runs Linux. It compile-checks every crate for
Windows and runs the platform-independent tests, but only your PC can run the tray, the
hotkeys, the PC control and speech. This page is the checklist for each milestone.

## Build

Install Rust from https://rustup.rs (the MSVC toolchain, with the "Desktop development with
C++" build tools it offers), then in the repo folder:

```powershell
cargo test --workspace
cargo build --release -p kyra -p kyra-voice
target\release\kyra.exe --version
```

## Milestone 0: save and scaffold

- [ ] `python-final-v22` tag exists on GitHub.
- [ ] `cargo build --release` succeeds and `kyra.exe --version` prints `kyra 2.0.0-alpha.1`.
- [ ] Speech spike, unpackaged: run `target\release\kyra-speech-spike.exe` and note what each
      of the three steps prints.
- [ ] Speech spike, packaged: build debug (`cargo build -p kyra-voice`), run
      `packaging\windows\dev-identity\register.ps1` from an admin PowerShell (it needs the
      Windows SDK; read the top of the script first), then run
      `target\debug\kyra-speech-spike.exe` again. "Hey Kyra" should be heard with Wi-Fi off
      and one sentence dictated with Wi-Fi on.
- [ ] The Windows build workflow on GitHub is green.

## Milestone 1: core and PC control

Start `target\release\kyra.exe` from a terminal. Type these at the `>` prompt:

- [ ] The tray icon appears in under a second.
- [ ] `open notepad`, then `close notepad`.
- [ ] `open youtube` opens your browser.
- [ ] `set volume to 30%`, then `undo` puts the old volume back.
- [ ] `set brightness to 50%` (laptop panel or a DDC/CI monitor).
- [ ] Click another window, come back, type `snap left`: the other window snaps, not the
      terminal. Then `undo`.
- [ ] `take a screenshot`: a file appears in Pictures\Screenshots.
- [ ] `set a timer for 1 minute`: a sound and a message after a minute.
- [ ] `battery status`.
- [ ] `shut down my computer` asks first, and `no` cancels it.
- [ ] Ctrl+. from any app logs a stop (speech arrives in milestone 3).
- [ ] Task Manager shows kyra.exe under 30 MB after 5 idle minutes.
- [ ] `kyra actions` lists what you just did with the rule that allowed it.
- [ ] `kyra doctor` reports Windows, config, database and Claude Code.

Also worth a try: `mute`, `volume up`, `next song`, `minimize`, `show desktop`,
`turn off wifi` (asks first), `what time is it`, `system info`, `go to sleep`, `exit`.

## Milestone 2: brain and MCP

Install Claude Code and sign in once (`claude`), then restart Kyra.

- [ ] `kyra doctor` shows Claude Code and a successful brain test turn.
- [ ] `tell me a fun fact about space` prints an answer within about 3 seconds.
- [ ] `open calculator and type 12 plus 5`: Claude opens Calculator and types it; `kyra actions`
      shows each step with source `brain`.
- [ ] Ask Claude to shut down the computer: Kyra asks you, and `no` cancels.
- [ ] With Wi-Fi off, a question gets the offline sentence and `open notepad` still works.
- [ ] Rename claude so it can't be found: Kyra says it needs Claude Code, PC commands still work.
- [ ] `claude mcp add kyra -- <path>\kyra.exe mcp`, then in your own Claude Code session ask it
      to open Notepad through Kyra.
- [ ] After 10 idle minutes the claude process has closed (Task Manager).

## Milestone 3: voice

Run the speech spike first (milestone 0). If it only works with identity, run
`packaging\windows\dev-identity\register.ps1` after building, and start `kyra.exe` from the
same `target` folder.

- [ ] "Hey Kyra" (pause) "what time is it?" is answered out loud.
- [ ] Saying "stop" during a long answer silences it within half a second; Ctrl+. does the same.
- [ ] Kyra's own voice from the speakers doesn't stop it at normal volume, and saying its name
      while it talks doesn't wake it.
- [ ] "Go to sleep", then "wake up" works; "stop listening" closes the mic and the tray shows it.
- [ ] Ctrl+Alt+K starts listening without the wake word.
- [ ] "Shut down my computer" asks, and you can answer "no" without saying "Hey Kyra".
- [ ] With Online speech recognition off, Kyra says once that dictation is off and still hears
      "Hey Kyra", "stop" and "wake up".
- [ ] Try `voice = "Heera"` (or another installed voice) and `rate = 1.2` in config.toml.

## Milestone 4: UI

Build it too: `cargo build --release -p kyra -p kyra-ui`, so `kyra-ui.exe` sits next to
`kyra.exe`.

- [ ] Starting Kyra shows the orb at the bottom right; it changes colour for listening,
      thinking, speaking and asleep during a real conversation.
- [ ] Click the orb to talk; drag it somewhere else; right-click opens the dashboard.
- [ ] Alt+K opens the command bar; typing "vol" shows the volume commands; Enter runs one; Esc closes.
- [ ] Ctrl+Alt+Space and the tray's "Open dashboard" open the dashboard.
- [ ] Conversation shows what you said and what Kyra answered; Actions lists decisions and
      "Undo last" works; Settings opens config.toml and shows "Made with Slint".
- [ ] Closing the dashboard leaves the orb; with `[ui] orb = false`, closing it ends kyra-ui.exe.
- [ ] Opening the dashboard adds less than 70 MB (Task Manager).
- [ ] Text is readable and focus is visible using only the keyboard.

## Milestone 5: Chrome

Set up Open Browser Use once (`docs/browser.md`), then start Kyra.

- [ ] "browser status" says Chrome is connected, with Open Browser Use's version.
- [ ] With three or more tabs open: "list my tabs" and "switch to the YouTube tab" do what they
      say, and Chrome comes to the front.
- [ ] With two Chrome windows open, "summarize this page" reads the one in front.
- [ ] "close the YouTube tab" closes it; with two YouTube tabs it asks which. "close all
      YouTube tabs" asks first; "no" leaves them.
- [ ] After "summarize this page" the tab sits in a "Kyra" group with Chrome's debugging bar;
      about 20 seconds later both are gone and the tab is still open.
- [ ] Ask Claude "summarize this page" on an article, and "click on Sent" in Gmail.
- [ ] Ask Claude to click a "Delete" or "Send" button: Kyra asks first. "Add to cart" on a
      shop is refused.
- [ ] `kyra actions` shows browser.page_read without the page's text.
- [ ] Close Chrome: "list my tabs" says Chrome isn't connected, and Kyra keeps working.
- [ ] `kyra doctor` shows the Chrome line.

## Milestone 6: routines

- [ ] "In 2 minutes, say hello": the routine appears on the Routines page and Kyra says hello
      on time, then (as a one-off) the routine disappears.
- [ ] Start a large download in Chrome, then "when this download finishes, shut down": Kyra
      asks once; after the download ends (about 15 seconds later) it starts the shutdown, and
      "undo" stops it.
- [ ] "When Notepad closes, say goodbye": open Notepad, close it, hear goodbye.
- [ ] "When I say good night, mute the sound": then "good night" mutes.
- [ ] "list my routines", "turn off the good night routine" (the page shows Off), "run good
      night" (runs anyway), "delete the good night routine".
- [ ] Edit `routines.toml` by hand (change a time): the Routines page shows it after Refresh.
      Break the file on purpose: the page shows the mistake and nothing runs; fix it again.
- [ ] On a laptop: a `battery_below` routine at a level just under the current one fires once
      while unplugged.
- [ ] A `wifi_joined` routine fires when you reconnect to that network.

## Milestone 6: memory, backups, screen reading, research

- [ ] "Remember that my sister's name is Asha", then ask Claude "what's my sister called?".
      "What do you remember about me?" lists it; "forget my sister" removes it.
- [ ] "Back up my Kyra data", change something (forget a fact, edit a routine), then "restore
      my last backup": it asks, and afterwards the fact and routine are back. A
      `-before-restore` backup exists in `%LOCALAPPDATA%\Kyra\backups`.
- [ ] Open a dialog that shows an error (for example Notepad, Save to a folder you can't write
      to) and ask "what does this error say?": Claude reads it out, no screenshot.
- [ ] Ask Claude to "click OK" in that dialog. Ask it to click a "Delete" button somewhere: it asks.
- [ ] In an app with little accessible text, "what's on my screen?" still answers (OCR).
- [ ] "Research the best budget phones in India": Kyra says it started, keeps answering other
      things, then says the report is ready and opens it from Documents\Kyra Reports. The
      page has a Sources list with working links.

## Milestone 7: installer, start with Windows, updates

Build the release files on your PC (`docs/releasing.md`, "Building release files by hand"),
or download them from the release workflow's run once a tag is pushed.

- [ ] On a clean Windows user account: trust `Kyra-signing.cer` (admin), open
      `Kyra.appinstaller`, install, open Kyra once. Sign out and in: Kyra starts by itself,
      with no console window.
- [ ] The dashboard's Settings page has "Start Kyra when I sign in to Windows" switched on. Switch
      it off: the tray's tick goes too, and after signing out and in Kyra doesn't start.
- [ ] Switch Kyra off in Task Manager > Startup apps: the Settings page shows it off.
- [ ] The tray's "Start with Windows" is ticked; untick it, sign out and in: Kyra doesn't
      start. "Start with Windows" by voice ticks it again.
- [ ] "Set up the browser" opens Open Browser Use's Web Store page (portable), or says what to run
      in a terminal (installed).
- [ ] Portable: unzip, run kyra.exe once: Task Manager > Startup apps shows Kyra. Say "don't
      start with Windows", restart Kyra: it stays off. "Check for updates" answers.
- [ ] Updates (needs two releases, e.g. a test repository via `[updates] repo`): the installed
      Kyra moves to the newer version after a restart; the portable one says it downloaded
      it, and after a restart `kyra --version` shows the new number.
- [ ] `kyra doctor` shows the install kind, startup and update lines.
- [ ] Ask Claude to "open Claude Code in C:\some\folder": a terminal opens with Claude Code there.

## After milestone 7: Chrome sites, page agent, inbox, suggestions

Chrome with Open Browser Use, signed in to Gmail and WhatsApp Web:

- [ ] "Open the latest email from <someone> and tell me what it says": Gmail opens it and
      Claude summarizes it.
- [ ] "Any unread WhatsApp chats?" lists them; "what did <name> say?" reads the chat.
- [ ] "Tell <a friend or yourself> on WhatsApp testing Kyra": Kyra asks "Send ... to ... on
      WhatsApp?" naming the chat and the words; "no" sends nothing; asked again, "yes" sends it
      and says "Sent to ...".
- [ ] In a Google Meet call: "who's in this meeting?", "mute my mic in Meet", "turn my camera
      off". "Say hi in the Meet chat" asks first.
- [ ] Page agent: on a site's settings or a simple form, "find the dark mode setting" or "fill
      in my name": Claude looks, clicks and types step by step. A page with "I agree to the
      terms" is refused; a Send button asks.
- [ ] Recipes: after Claude finishes a short job on a site, "remember how to do this"; then
      "run the <name> recipe" replays it, asking before any Send or Submit, and finishing the
      rest after your yes. `%APPDATA%\Kyra\recipes.toml` holds it.
- [ ] In a Meet call, "share my screen" asks, then Chrome's picker opens on screens; pick one
      and press Share. "Am I sharing?" says yes; "stop sharing" stops.
- [ ] "What did I miss?" the first time: Windows asks whether Kyra may read notifications
      (installed Kyra or development identity). After yes, it reads the new ones; asked again,
      "Nothing new."
- [ ] Suggestions: unplug a laptop below 15 percent (or set `battery_percent = 99` in
      `[suggestions]` and restart): within a minute Kyra says the battery level and offers to
      lower the brightness; "Kyra, yes" lowers it. "Don't interrupt me" stops further ones.
- [ ] Nothing is said during a full-screen video or presentation, or while you're away.

## After the rename to Kyra

- [ ] With an earlier Kayra build's folders present, start Kyra once: it says "I'm Kyra now",
      `%APPDATA%\Kyra` and `%LOCALAPPDATA%\Kyra` hold the old settings and memories, and
      the Kayra folders are gone.
- [ ] "Hey Kyra" wakes it, and so does "Hey Kira" / "Hey Keira". If a variant wakes it by
      mistake, remove it from `[voice] name_variants`.
- [ ] Chrome: remove the old Kayra or Kyra Bridge in chrome://extensions, then "set up the browser".

## What was only compile-checked in the cloud

Everything that calls Windows: the tray and hotkeys, every action in `kyra-hands`, the
speech spike, the voice engines, the whole of kyra-ui and `register.ps1`. Browser control
was tested on Windows with real headless Chrome 160 and Open Browser Use 1.1.0 on local test pages. Routines were tested
with a simulated clock and PC; the Windows battery and Wi-Fi readers were only compile-checked.
Screen reading (UI Automation, OCR) was only compile-checked; research was tested with a fake
`claude` script, not the real CLI and the web. The Gmail, WhatsApp and Meet steps were tested against a fake Chrome,
not the real sites; notification
reading and presence (idle time, Focus) were only compile-checked. The MSIX and portable packaging, the startup task
and Run key, and the PowerShell scripts were never run; the update logic was tested on Linux
with local folders, not with real releases. The brain was tested with a fake `claude` script, not the
real CLI. If one fails, `kyra actions` and the log in
`%LOCALAPPDATA%\Kyra\logs` say what Windows answered.

# Installing Kyra

Kyra needs Windows 10 (version 2004 or later) or Windows 11, and Claude Code signed in for
anything beyond PC commands (install it from claude.com/claude-code and run `claude` once).

## Coming from Kayra

Kyra was called Kayra. The first time Kyra starts, it moves `%APPDATA%\Kayra`,
`%LOCALAPPDATA%\Kayra` and `Documents\Kayra Reports` to their Kyra names (settings, routines,
recipes, memories, backups) and moves a portable start-with-Windows entry over. Reload the Chrome
extension from its new folder (say "set up the browser extension"); its ID stays the same.

## The installer (recommended)

1. From the latest release on GitHub, if the release includes `Kyra-signing.cer` (a
   self-signed release): open an **admin** PowerShell in your Downloads folder and run
   `Import-Certificate -FilePath .\Kyra-signing.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople`.
   You do this once per certificate. Releases signed by a certificate authority skip it.
2. Open `Kyra.appinstaller` (not the .msix) and click Install.
3. Open Kyra from the Start menu once. From then on it starts when you sign in.

Installing from `Kyra.appinstaller` is what keeps Kyra up to date: each time it starts,
Windows checks the latest release and updates Kyra in the background; the new version is used
on the next start. To stop starting with Windows, say "don't start with Windows", untick
"Start with Windows" in the tray menu, or switch it off in Task Manager > Startup apps.
Uninstall from Settings > Apps like any app; your settings and data stay in
`%APPDATA%\Kyra` and `%LOCALAPPDATA%\Kyra` until you delete them.

The installed Kyra has its own package identity, so Windows speech recognition works
without the development identity step.

## Portable

1. Unzip `Kyra-<version>-portable-x64.zip` anywhere you can write (for example
   `C:\Users\<you>\Apps\Kyra`).
2. Run `kyra.exe`. From then on it starts when you sign in; to stop that, say "don't start with
   Windows" or untick it in the tray menu. Kyra remembers your choice.

A portable Kyra updates itself: once a day it checks the latest release, downloads the zip,
checks it against `SHA256SUMS`, and swaps it in the next time Kyra starts (the old files are
kept as `*.old` until the start after that). Delete `kyra.portable` from the folder, or set
`[updates] enabled = false`, to stop that. If Windows speech doesn't work in the portable
Kyra, use the installer, which gives Kyra the identity Windows speech may need.

## Chrome

Say "set up the browser extension". Kyra puts the Kyra Bridge extension in a folder, opens
it and tells you the three clicks in `chrome://extensions` (Developer mode, Load unpacked,
choose the folder). Details in `browser.md`.

## Development builds

See the README: `cargo build --release -p kyra -p kyra-ui`, then `target\release\kyra.exe`.
A development build only tells you that a newer release exists; update it with git.

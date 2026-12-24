# kayra-update

Updates. Pure logic plus two Windows tools Kayra doesn't have to carry: `curl.exe` (downloads)
and `tar.exe` (unzipping), both part of Windows 10 and 11.

| File | What |
| --- | --- |
| `src/version.rs` | `Version`: parse tags like `v2.1.0-beta.2`, semver ordering, the MSIX four-part form |
| `src/github.rs` | The latest release (or newest including pre-releases) from GitHub's API; assets off github.com are ignored |
| `src/install.rs` | `install_kind` (MSIX, portable, development), `SHA256SUMS` checks, `apply_pending` swap with rollback, `cleanup_old` |
| `src/lib.rs` | `UpdateSettings` (`[updates]`), `check`, `stage` (download, verify, unpack, mark pending) |

Who does what:

- MSIX installs: Windows (App Installer, from `Kayra.appinstaller`). Kayra only reports.
- Portable installs: the daily check in kayra.exe calls `Core::check_for_updates`
  (`kayra-core/src/update.rs`), which stages the zip; kayra.exe calls `apply_pending` first
  thing on the next start and restarts itself.
- Development builds: reported only.

The release asset names are a contract with `packaging/windows/release.ps1` (`docs/releasing.md`).

# Packaging

Windows only. See `docs/install.md` for users and `docs/releasing.md` for making a release.

| Path | What |
| --- | --- |
| `windows/release.ps1` | Builds every release file into `target\dist`: MSIX, `Kayra.appinstaller`, portable zip, `SHA256SUMS` |
| `windows/new-signing-cert.ps1` | Makes the one long-lived signing certificate that releases should share |
| `windows/msix/AppxManifest.xml` | The MSIX package: full-trust app, startup task "KayraStartup", microphone and internet |
| `windows/msix/Kayra.appinstaller` | App Installer file: checks for a newer release every time Kayra starts |
| `windows/msix/kayra.exe.manifest` | Release manifest embedded in kayra.exe (`KAYRA_PACKAGING=release`) |
| `windows/msix/Assets` | Package logos |
| `windows/dev-identity/` | Development only: a sparse package giving `target\debug` builds identity (`register.ps1`) |

Release builds use `cargo build --release -p kayra -p kayra-ui --features kayra/gui` with
`KAYRA_PACKAGING=release`: both programs are windowed (no console at sign-in) and kayra.exe
carries no link to the development package. `.github/workflows/release.yml` runs `release.ps1`
on every `v*` tag; `.github/workflows/windows.yml` runs it unsigned on every push to catch
packaging mistakes.

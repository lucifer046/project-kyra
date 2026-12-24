# Releasing Kayra

For whoever publishes Kayra (or an AI doing it for them). Nothing here happens by itself:
a release starts when someone pushes a version tag.

## Once: a signing certificate

App Installer updates an installed Kayra only when every release is signed with the same
certificate, so make one and keep it:

```powershell
powershell -ExecutionPolicy Bypass -File packaging\windows\new-signing-cert.ps1 -OutDir C:\keys
```

Add two repository secrets (GitHub > Settings > Secrets and variables > Actions):
`KAYRA_SIGNING_PFX` = the contents of `kayra-signing.b64.txt`, and `KAYRA_SIGNING_PASSWORD`.
Keep `kayra-signing.pfx` backed up; publish `kayra-signing.cer` with releases (the workflow
does when it self-signs) or tell users to trust it once (`install.md`). A certificate from a
certificate authority or Azure Trusted Signing works the same way and needs no trust step.

Without the secrets, the workflow self-signs each release with a new key: it installs (after
trusting that release's .cer) but can't update an earlier install.

## Each release

1. Update `version` in the root `Cargo.toml` (`[workspace.package]`), e.g. `2.0.1`, or
   `2.1.0-beta.1` for a pre-release. Run `cargo build` so `Cargo.lock` follows.
2. Note user-visible changes in `docs/roadmap.md` if they move between Done/Next/Pending.
3. Commit, then tag and push the tag (this is the step that publishes):

```powershell
git tag v2.0.1
git push origin v2.0.1
```

4. `.github/workflows/release.yml` tests, checks that the tag matches the version, builds with
   `packaging\windows\release.ps1`, and creates the GitHub release with:
   `Kayra-x64.msix`, `Kayra.appinstaller`, `Kayra-<version>-portable-x64.zip`, `SHA256SUMS`
   (and `Kayra-signing.cer` when self-signed). A tag with a `-` (like `v2.1.0-beta.1`) becomes
   a pre-release, which installed Kayras ignore unless `[updates] prerelease = true`.

Installed Kayras pick the release up on their next start; portable ones within a day.

## Building release files by hand

On Windows with Rust and the Windows SDK:
`powershell -ExecutionPolicy Bypass -File packaging\windows\release.ps1 [-PfxPath ... -PfxPassword ...]`.
Files land in `target\dist`.

## Rules

- The release asset names are part of the update protocol: `Kayra.appinstaller` and
  `Kayra-x64.msix` are what App Installer fetches from `releases/latest/download`, and
  `Kayra-<version>-portable-x64.zip` plus `SHA256SUMS` are what `kayra-update` looks for.
  Change them only together with `packaging/windows/msix/Kayra.appinstaller` and
  `crates/kayra-update`.
- The MSIX version is the first three numbers plus `.0`; a pre-release and its final release
  share an MSIX version, so bump the patch number for a new beta that should update betas.
- Never publish a release that failed its tests or the Windows checklist.

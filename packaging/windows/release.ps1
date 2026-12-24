<#
.SYNOPSIS
  Builds Kayra's release files into target\dist.

.DESCRIPTION
  - Kayra-x64.msix           the installer package (signed)
  - Kayra.appinstaller       install from this to get automatic updates (see docs/install.md)
  - Kayra-<ver>-portable-x64.zip   the portable folder (unzip and run kayra.exe; updates itself)
  - Kayra-signing.cer        the public certificate, when the package is self-signed
  - SHA256SUMS               checksums of all of the above; Kayra's updater checks them

  The release workflow (.github/workflows/release.yml) runs this on every version tag. You can
  run it yourself on Windows with Rust and the Windows SDK installed.

  Signing: with -PfxPath, the package is signed with that certificate and the publisher is its
  subject. Without it, a self-signed certificate "CN=KayraDev" is made in your user store and
  its public half is written to Kayra-signing.cer. MSIX packages only install when their
  certificate is trusted, and App Installer only updates Kayra when every release is signed
  with the same certificate: make one with new-signing-cert.ps1 and keep it (docs/releasing.md).

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File packaging\windows\release.ps1
  powershell -ExecutionPolicy Bypass -File packaging\windows\release.ps1 -PfxPath C:\keys\kayra.pfx -PfxPassword (Read-Host)
#>
param(
    [string] $PfxPath = "",
    [string] $PfxPassword = "",
    [string] $BaseUrl = "https://github.com/lucifer046/project-kayra/releases/latest/download",
    [switch] $SkipSign,
    [switch] $SkipBuild
)
$ErrorActionPreference = "Stop"
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$repo = Resolve-Path (Join-Path $here "..\..")
Set-Location $repo

function Find-SdkTool($name) {
    $hit = Get-Command $name -ErrorAction SilentlyContinue
    if ($hit) { return $hit.Source }
    $kits = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
    $found = Get-ChildItem $kits -Recurse -Filter $name -ErrorAction SilentlyContinue |
        Where-Object FullName -like "*\x64\*" | Sort-Object FullName -Descending | Select-Object -First 1
    if (-not $found) { throw "$name not found. Install the Windows SDK (winget install Microsoft.WindowsSDK.10.0.26100)." }
    return $found.FullName
}

# ── Version ──
$meta = cargo metadata --no-deps --format-version 1 | ConvertFrom-Json
$version = ($meta.packages | Where-Object name -eq "kayra").version
$numbers = $version.Split("-")[0].Split(".")
$msixVersion = "$($numbers[0]).$($numbers[1]).$($numbers[2]).0"
Write-Host "Kayra $version (package $msixVersion)"

# ── Build: windowed, with the release manifest ──
if (-not $SkipBuild) {
    $env:KAYRA_PACKAGING = "release"
    cargo build --release --locked -p kayra -p kayra-ui --features kayra/gui
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
}
$bin = Join-Path $repo "target\release"
$dist = Join-Path $repo "target\dist"
if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
New-Item -ItemType Directory -Force -Path $dist | Out-Null

function Copy-AppFiles($to) {
    New-Item -ItemType Directory -Force -Path "$to\extension" | Out-Null
    Copy-Item "$bin\kayra.exe", "$bin\kayra-ui.exe" $to
    Copy-Item "$repo\extension\kayra-bridge" "$to\extension\kayra-bridge" -Recurse
}

# ── Portable zip ──
$portable = Join-Path $dist "portable\Kayra"
Copy-AppFiles $portable
Set-Content "$portable\kayra.portable" "This folder is a portable Kayra. It updates itself from GitHub releases; delete this file to stop that." -Encoding ascii
Set-Content "$portable\README.txt" @"
Kayra $version, portable.

Run kayra.exe. Kayra lives in the tray; Alt+K opens the command bar, Ctrl+Alt+Space the dashboard.
Say "start with Windows" to start it when you sign in.
Settings: %APPDATA%\Kayra\config.toml. Data: %LOCALAPPDATA%\Kayra.
Docs: https://github.com/lucifer046/project-kayra/tree/main/docs
"@ -Encoding ascii
$zip = Join-Path $dist "Kayra-$version-portable-x64.zip"
Compress-Archive -Path "$portable\*" -DestinationPath $zip
Remove-Item (Join-Path $dist "portable") -Recurse -Force

# ── MSIX ──
$makeappx = Find-SdkTool "makeappx.exe"
$layout = Join-Path $dist "msix-layout"
Copy-AppFiles $layout
New-Item -ItemType Directory -Force -Path "$layout\Assets" | Out-Null
Copy-Item "$here\msix\Assets\*.png" "$layout\Assets"

$cert = $null
$publisher = "CN=KayraDev"
if ($PfxPath) {
    $cert = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2($PfxPath, $PfxPassword)
    $publisher = $cert.Subject
} elseif (-not $SkipSign) {
    $cert = Get-ChildItem Cert:\CurrentUser\My | Where-Object Subject -eq $publisher |
        Where-Object { $_.EnhancedKeyUsageList.ObjectId -contains "1.3.6.1.5.5.7.3.3" } | Select-Object -First 1
    if (-not $cert) {
        $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $publisher `
            -CertStoreLocation Cert:\CurrentUser\My -KeyUsage DigitalSignature `
            -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
    }
    Export-Certificate -Cert $cert -FilePath (Join-Path $dist "Kayra-signing.cer") | Out-Null
}

$manifest = (Get-Content "$here\msix\AppxManifest.xml" -Raw).Replace("{VERSION}", $msixVersion).Replace("{PUBLISHER}", $publisher)
Set-Content "$layout\AppxManifest.xml" $manifest -Encoding utf8
$msix = Join-Path $dist "Kayra-x64.msix"
& $makeappx pack /o /d $layout /p $msix
if ($LASTEXITCODE -ne 0) { throw "MakeAppx failed" }
Remove-Item $layout -Recurse -Force

if (-not $SkipSign) {
    $signtool = Find-SdkTool "signtool.exe"
    if ($PfxPath) {
        & $signtool sign /fd SHA256 /f $PfxPath /p $PfxPassword /tr http://timestamp.digicert.com /td SHA256 $msix
    } else {
        & $signtool sign /fd SHA256 /sha1 $cert.Thumbprint $msix
    }
    if ($LASTEXITCODE -ne 0) { throw "SignTool failed" }
}

$appinstaller = (Get-Content "$here\msix\Kayra.appinstaller" -Raw).Replace("{VERSION}", $msixVersion).Replace("{PUBLISHER}", $publisher).Replace("{BASE}", $BaseUrl.TrimEnd("/"))
Set-Content (Join-Path $dist "Kayra.appinstaller") $appinstaller -Encoding utf8

# ── Checksums ──
$sums = Get-ChildItem $dist -File | Sort-Object Name | ForEach-Object {
    "$((Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower())  $($_.Name)"
}
Set-Content (Join-Path $dist "SHA256SUMS") $sums -Encoding ascii

Write-Host "Release files in $dist :"
Get-ChildItem $dist | Format-Table Name, Length

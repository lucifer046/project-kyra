<#
.SYNOPSIS
  Gives Kayra's development builds package identity on this PC (milestone 0 speech spike).

.DESCRIPTION
  Builds a sparse "Kayra.Dev" package that points at target\debug (or target\release), signs
  it with a self-signed certificate, trusts that certificate on this PC and registers the
  package. After this, kayra.exe and kayra-speech-spike.exe run from that folder have
  package identity.

  What it changes on your PC, so you can decide before running it:
    - creates a self-signed code-signing certificate "CN=KayraDev" in your user store
    - adds that certificate to Local Machine > Trusted People (needs an admin PowerShell)
    - registers the Kayra.Dev package for your user
  Undo everything with:  .\register.ps1 -Remove

  Needs the Windows SDK for MakeAppx.exe and SignTool.exe
  (winget install Microsoft.WindowsSDK.10.0.26100, or the "Windows SDK" in the VS Installer).

.EXAMPLE
  cargo build -p kayra -p kayra-voice
  powershell -ExecutionPolicy Bypass -File packaging\windows\dev-identity\register.ps1
#>
param(
    [ValidateSet("debug", "release")] [string] $Profile = "debug",
    [switch] $Remove
)
$ErrorActionPreference = "Stop"
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$repo = Resolve-Path (Join-Path $here "..\..\..")
$out = Join-Path $repo "target\dev-identity"
$subject = "CN=KayraDev"

if ($Remove) {
    Get-AppxPackage -Name "Kayra.Dev" | Remove-AppxPackage
    Get-ChildItem Cert:\CurrentUser\My | Where-Object Subject -eq $subject | Remove-Item
    Get-ChildItem Cert:\LocalMachine\TrustedPeople -ErrorAction SilentlyContinue |
        Where-Object Subject -eq $subject | Remove-Item -ErrorAction SilentlyContinue
    Write-Host "Removed the Kayra.Dev package and certificate."
    return
}

function Find-SdkTool($name) {
    $hit = Get-Command $name -ErrorAction SilentlyContinue
    if ($hit) { return $hit.Source }
    $kits = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
    $found = Get-ChildItem $kits -Recurse -Filter $name -ErrorAction SilentlyContinue |
        Where-Object FullName -like "*\x64\*" | Sort-Object FullName -Descending | Select-Object -First 1
    if (-not $found) { throw "$name not found. Install the Windows SDK (see the help at the top of this script)." }
    return $found.FullName
}

$makeappx = Find-SdkTool "makeappx.exe"
$signtool = Find-SdkTool "signtool.exe"
$exeDir = Join-Path $repo "target\$Profile"
foreach ($exe in @("kayra.exe", "kayra-speech-spike.exe")) {
    if (-not (Test-Path (Join-Path $exeDir $exe))) {
        throw "Build first: cargo build -p kayra -p kayra-voice $(if ($Profile -eq 'release') { '--release' })"
    }
}

New-Item -ItemType Directory -Force -Path "$out\pkg\Assets" | Out-Null
Copy-Item "$here\AppxManifest.xml" "$out\pkg\AppxManifest.xml" -Force
Copy-Item "$here\Assets\*.png" "$out\pkg\Assets" -Force

$cert = Get-ChildItem Cert:\CurrentUser\My | Where-Object Subject -eq $subject | Select-Object -First 1
if (-not $cert) {
    $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $subject `
        -CertStoreLocation Cert:\CurrentUser\My -KeyUsage DigitalSignature `
        -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
}
$cer = "$out\KayraDev.cer"
Export-Certificate -Cert $cert -FilePath $cer | Out-Null
try {
    Import-Certificate -FilePath $cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
} catch {
    throw "Trusting the certificate needs an admin PowerShell. Run this script again as administrator."
}

$msix = "$out\Kayra.Dev.msix"
& $makeappx pack /o /nv /d "$out\pkg" /p $msix | Out-Null
& $signtool sign /fd SHA256 /sha1 $cert.Thumbprint $msix | Out-Null

Get-AppxPackage -Name "Kayra.Dev" | Remove-AppxPackage
Add-AppxPackage -Path $msix -ExternalLocation $exeDir
Write-Host "Registered Kayra.Dev for $exeDir. Run kayra.exe or kayra-speech-spike.exe from there to test with identity."

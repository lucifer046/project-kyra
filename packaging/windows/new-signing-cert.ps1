<#
.SYNOPSIS
  Makes one long-lived self-signed code-signing certificate for Kayra releases.

.DESCRIPTION
  App Installer only updates an installed Kayra when the new package is signed with the same
  certificate as the old one, so releases need one certificate that you keep. This script
  makes it (valid for 5 years) and writes, into the folder you choose:
    kayra-signing.pfx      the private certificate: keep it secret and backed up
    kayra-signing.cer      the public half: install it on each PC that installs Kayra
    kayra-signing.b64.txt  the .pfx as base64, for the KAYRA_SIGNING_PFX repository secret

  What it changes on this PC: adds the certificate to your user's personal store.
  A certificate from a certificate authority (or Azure Trusted Signing) works the same way and
  needs no trust step on each PC; pass its .pfx to release.ps1 instead.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File packaging\windows\new-signing-cert.ps1 -OutDir C:\keys
#>
param(
    [Parameter(Mandatory = $true)] [string] $OutDir,
    [string] $Subject = "CN=KayraDev"
)
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$password = Read-Host "Choose a password for the .pfx" -AsSecureString
$cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $Subject `
    -CertStoreLocation Cert:\CurrentUser\My -KeyUsage DigitalSignature -NotAfter (Get-Date).AddYears(5) `
    -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
$pfx = Join-Path $OutDir "kayra-signing.pfx"
Export-PfxCertificate -Cert $cert -FilePath $pfx -Password $password | Out-Null
Export-Certificate -Cert $cert -FilePath (Join-Path $OutDir "kayra-signing.cer") | Out-Null
[Convert]::ToBase64String([IO.File]::ReadAllBytes($pfx)) | Set-Content (Join-Path $OutDir "kayra-signing.b64.txt") -Encoding ascii
Write-Host "Done. Add kayra-signing.b64.txt as the KAYRA_SIGNING_PFX secret and the password as KAYRA_SIGNING_PASSWORD (docs/releasing.md)."

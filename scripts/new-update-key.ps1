# Makes Quiet Type's update key: the key every release is signed with (docs/learn/27-updates.md).
#
#   powershell -ExecutionPolicy Bypass -File scripts\new-update-key.ps1 -KeyFile "$HOME\Documents\Quiet Type key\quiet-type-update.key"
#
# - The private key is saved to -KeyFile, locked with a password you type (twice, hidden).
#   Keep the file AND the password: without both, no update can ever be signed again, and
#   everyone would have to download the next Quiet Type by hand.
# - Only the public half goes into the repository (src/update/update-key.pub): that is what
#   Quiet Type checks updates with. It is safe to publish.
# - Nothing secret is printed, logged or put in git.
param(
  [Parameter(Mandatory = $true)][string]$KeyFile
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
# Passwords with accents or other scripts reach the tool as UTF-8, as they do in CI.
$OutputEncoding = New-Object System.Text.UTF8Encoding $false

# 1. Where the key goes: a new file, outside this repository.
$KeyFile = [System.IO.Path]::GetFullPath($KeyFile)
if (Test-Path $KeyFile) { throw "$KeyFile already exists. A key is never overwritten: choose another name." }
if ($KeyFile.StartsWith([System.IO.Path]::GetFullPath($root) + '\', [StringComparison]::OrdinalIgnoreCase)) {
  throw 'Keep the key outside the Quiet Type folder, so it can never end up on GitHub.'
}
$public = Join-Path $root 'src\update\update-key.pub'
if ((Get-Content -Raw $public).Trim() -ne 'none') {
  Write-Host 'Quiet Type already has an update key (src\update\update-key.pub).' -ForegroundColor Yellow
  Write-Host 'A new key means copies of Quiet Type that hold the old one can no longer update themselves.'
  if ((Read-Host 'Type REPLACE to make a new key anyway') -cne 'REPLACE') { Write-Host 'Nothing changed.'; exit 1 }
}
New-Item -ItemType Directory -Force (Split-Path $KeyFile -Parent) | Out-Null

# 2. The small signing tool (tools/update-key), built from this repository.
Write-Host 'Building the key tool...'
cargo build --release --locked --quiet --manifest-path "$root\tools\update-key\Cargo.toml" --target-dir "$root\target\update-key"
if ($LASTEXITCODE -ne 0) { throw 'Building tools/update-key failed.' }
$tool = "$root\target\update-key\release\update-key.exe"

# 3. The password, twice, never shown.
function Read-Secret($prompt) {
  $secure = Read-Host $prompt -AsSecureString
  $ptr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
  try { [Runtime.InteropServices.Marshal]::PtrToStringBSTR($ptr) } finally { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($ptr) }
}
$password = Read-Secret 'Choose a password for the key (at least 14 characters)'
if ($password.Length -lt 14) { throw 'The password must be at least 14 characters. Nothing was made.' }
if ((Read-Secret 'Type it again') -cne $password) { throw "The two passwords don't match. Nothing was made." }

# 4. The key. The password goes to the tool's input, never on its command line.
$hex = ($password | & $tool new $KeyFile)
$code = $LASTEXITCODE
$password = $null
if ($code -ne 0 -or "$hex".Trim() -notmatch '^[0-9a-f]{64}$') { throw 'Making the key failed.' }
Set-Content -Encoding ascii -NoNewline -Path $public -Value ("$hex".Trim() + "`n")

Write-Host ''
Write-Host 'Done.' -ForegroundColor Green
Write-Host "  Private key (secret): $KeyFile"
Write-Host "  Public key (in the repo): src\update\update-key.pub"
Write-Host ''
Write-Host 'Now, before anything else:'
Write-Host '  1. Copy the key file to a USB stick, and keep that stick somewhere safe.'
Write-Host '  2. Save the password in your password manager.'
Write-Host '  3. Give GitHub both, as repository secrets, so it can sign releases (docs/learn/27-updates.md):'
Write-Host "       Get-Content -Raw '$KeyFile' | gh secret set QT_UPDATE_KEY --repo musahyderr/quiettype"
Write-Host '       gh secret set QT_UPDATE_KEY_PASSWORD --repo musahyderr/quiettype     (it asks for the password)'
Write-Host '  4. Commit src\update\update-key.pub.'

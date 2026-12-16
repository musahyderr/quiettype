# Makes Quiet Type's two update keys (docs/learn/27-updates.md):
#   - the MAIN key, which signs every release (CI uses it), and
#   - a SPARE key, kept somewhere else and used only if the main key or its password is lost.
#
#   powershell -ExecutionPolicy Bypass -File scripts\new-update-key.ps1 -KeyFile "$HOME\Documents\Quiet Type key\quiet-type-update.key" -SpareFile "E:\Quiet Type spare key\quiet-type-update-spare.key"
#
# (E: is the USB stick in this example: use your stick's letter.)
#
# - Each private key is saved to its file, locked with its own password, typed twice, hidden.
#   The two passwords must be different. Keep each key's file AND password, apart from the other key's.
# - Only the public halves go into the repository (src/update/update-key.pub): Quiet Type
#   accepts an update signed by either. They are safe to publish.
# - No key file is ever overwritten. Nothing secret is printed, logged or put in git.
param(
  [Parameter(Mandatory = $true)][string]$KeyFile,
  [Parameter(Mandatory = $true)][string]$SpareFile
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
# Passwords with accents or other scripts reach the tool as UTF-8, as they do in CI.
$OutputEncoding = New-Object System.Text.UTF8Encoding $false

# 1. Where the keys go: two new files, outside this repository, in two different folders.
$KeyFile = [System.IO.Path]::GetFullPath($KeyFile)
$SpareFile = [System.IO.Path]::GetFullPath($SpareFile)
$repo = [System.IO.Path]::GetFullPath($root) + '\'
foreach ($file in @($KeyFile, $SpareFile)) {
  if (Test-Path $file) { throw "$file already exists. A key is never overwritten: choose another name." }
  if ($file.StartsWith($repo, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Keep the keys outside the Quiet Type folder, so they can never end up on GitHub.'
  }
}
if ((Split-Path $KeyFile -Parent) -eq (Split-Path $SpareFile -Parent)) {
  throw 'Put the spare key somewhere else than the main key (a USB stick, say): if one place is lost, the other survives.'
}
$public = Join-Path $root 'src\update\update-key.pub'
if ((Get-Content $public) -match '^[0-9a-f]{64}$') {
  Write-Host 'Quiet Type already has update keys (src\update\update-key.pub).' -ForegroundColor Yellow
  Write-Host 'New keys mean copies of Quiet Type that hold only the old ones can no longer update themselves.'
  if ((Read-Host 'Type REPLACE to make new keys anyway') -cne 'REPLACE') { Write-Host 'Nothing changed.'; exit 1 }
}

# 2. The small signing tool (tools/update-key), built from this repository.
Write-Host 'Building the key tool...'
cargo build --release --locked --quiet --manifest-path "$root\tools\update-key\Cargo.toml" --target-dir "$root\target\update-key"
if ($LASTEXITCODE -ne 0) { throw 'Building tools/update-key failed.' }
$tool = "$root\target\update-key\release\update-key.exe"

# 3. A password, twice, never shown.
function Read-Secret($prompt) {
  $secure = Read-Host $prompt -AsSecureString
  $ptr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
  try { [Runtime.InteropServices.Marshal]::PtrToStringBSTR($ptr) } finally { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($ptr) }
}
function Read-NewPassword($which) {
  $password = Read-Secret "Choose a password for the $which key (at least 14 characters)"
  if ($password.Length -lt 14) { throw 'The password must be at least 14 characters. Nothing was made.' }
  if ((Read-Secret 'Type it again') -cne $password) { throw "The two passwords don't match. Nothing was made." }
  $password
}

# 4. One key. The password goes to the tool's input, never on its command line.
function New-Key($file, $password) {
  New-Item -ItemType Directory -Force (Split-Path $file -Parent) | Out-Null
  $hex = ($password | & $tool new $file)
  if ($LASTEXITCODE -ne 0 -or "$hex".Trim() -notmatch '^[0-9a-f]{64}$') { throw "Making the key in $file failed." }
  "$hex".Trim()
}

$mainPassword = Read-NewPassword 'MAIN'
Write-Host 'Now the spare key. Give it a DIFFERENT password, and keep that password apart from the main one.'
$sparePassword = Read-NewPassword 'SPARE'
if ($sparePassword -ceq $mainPassword) { throw 'The spare key needs its own password, not the main one. Nothing was made.' }

$main = New-Key $KeyFile $mainPassword
$mainPassword = $null
try {
  $spare = New-Key $SpareFile $sparePassword
} catch {
  # Don't leave half a pair: the new main key has never been used, so it can go.
  Remove-Item -Force $KeyFile -ErrorAction SilentlyContinue
  throw
} finally {
  $sparePassword = $null
}

$list = @(
  "# Quiet Type's update keys: public halves only, safe to publish (docs/learn/27-updates.md)."
  '# main: signs every release'
  $main
  '# spare: kept apart, used only if the main key is lost'
  $spare
) -join "`n"
Set-Content -Encoding ascii -NoNewline -Path $public -Value ($list + "`n")

Write-Host ''
Write-Host 'Done.' -ForegroundColor Green
Write-Host "  Main key (secret):  $KeyFile"
Write-Host "  Spare key (secret): $SpareFile"
Write-Host '  Public keys (in the repo): src\update\update-key.pub'
Write-Host ''
Write-Host 'Now, before anything else:'
Write-Host '  1. Main key: save its password in your password manager, and copy its file somewhere'
Write-Host '     safe too (a second USB stick, or attached to the password manager entry).'
Write-Host '  2. Spare key: keep its USB stick in another place from your computer (a drawer at'
Write-Host '     a family member''s home, say). Store its password apart from the stick and from the'
Write-Host '     main password: its own password manager entry, or on paper kept somewhere else.'
Write-Host '  3. Give GitHub the MAIN key and its password, as repository secrets (docs/learn/27-updates.md):'
Write-Host "       Get-Content -Raw '$KeyFile' | gh secret set QT_UPDATE_KEY --repo musahyderr/quiettype"
Write-Host '       gh secret set QT_UPDATE_KEY_PASSWORD --repo musahyderr/quiettype     (it asks for the password)'
Write-Host '     The spare never goes to GitHub unless the main key is lost.'
Write-Host '  4. Commit src\update\update-key.pub.'

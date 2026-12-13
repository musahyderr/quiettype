# Installs the privacy check as git's pre-commit hook in this copy of the repo.
# Run once after cloning: powershell -File scripts/install-hooks.ps1

$root = git rev-parse --show-toplevel
$hook = Join-Path $root '.git/hooks/pre-commit'
$body = "#!/bin/sh`nexec powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check-private.ps1`n"
[System.IO.File]::WriteAllText($hook, $body, (New-Object System.Text.UTF8Encoding $false))
Write-Host "Privacy check installed: $hook"

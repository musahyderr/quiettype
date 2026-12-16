# Blocks a commit that would put something private or huge into git.
# Runs automatically before every commit (installed by scripts/install-hooks.ps1).
# Exit 0 = safe to commit. Exit 1 = blocked, with the reasons printed.

$ErrorActionPreference = 'Stop'
$maxBytes = 5MB
$problems = @()

$blockedPath = '\.(db|db-wal|db-shm|wav|onnx|bin|gguf|part|key)$|^(models|recordings|debug)/|(^|/)\.env'
$secretPatterns = [ordered]@{
    'GitHub token'          = 'gh[pousr]_[A-Za-z0-9]{20,}'
    'Hugging Face token'    = 'hf_[A-Za-z0-9]{20,}'
    'API key (sk-...)'      = 'sk-[A-Za-z0-9-]{20,}'
    'private key'           = '-----BEGIN [A-Z ]*PRIVATE KEY-----'
    'Quiet Type update key' = 'quiet-type-update-key-1\s+public [0-9a-f]{64}'
    'personal email address' = '[A-Za-z0-9._%+-]+@(gmail|outlook|yahoo|hotmail)\.com'
}

$staged = git diff --cached --name-only --diff-filter=ACMR
foreach ($file in $staged) {
    if ($file -match $blockedPath) {
        $problems += "${file}: private or model/data file type"
        continue
    }
    $size = [int64](git cat-file -s ":$file")
    if ($size -gt $maxBytes) {
        $problems += "${file}: bigger than 5 MB ($([math]::Round($size / 1MB, 1)) MB)"
        continue
    }
    if ($file -eq 'scripts/check-private.ps1') { continue }  # this file holds the patterns themselves
    $text = (git show ":$file") -join "`n"
    foreach ($name in $secretPatterns.Keys) {
        if ($text -match $secretPatterns[$name]) {
            $problems += "${file}: looks like it contains a $name"
        }
    }
}

if ($problems.Count -gt 0) {
    Write-Host 'Commit blocked: this would put something private into git.' -ForegroundColor Red
    $problems | ForEach-Object { Write-Host "  - $_" }
    Write-Host 'Unstage it (git reset <file>) or move it out of the repo.'
    exit 1
}
exit 0

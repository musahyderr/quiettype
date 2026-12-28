# Builds Quiet Type's Windows installer: target\installer\QuietType-<version>-x64-setup.exe
# Needs Inno Setup 6 (https://jrsoftware.org/isinfo.php) and the Visual Studio C++ build tools.
# Usage, from the repo root:  powershell -File scripts\build-installer.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

# 1. The program, built fresh. It is built through neutral folder links (C:\Users\Public\qtb),
#    and Rust's own paths are remapped, so no path from the build machine (its user name,
#    home folder) ends up inside the program. The C/C++ parts (whisper.cpp, aws-lc) ignore
#    Rust's remapping, which is why the links are needed.
$neutral = 'C:\Users\Public\qtb'
New-Item -ItemType Directory -Force $neutral | Out-Null
# The library sources must sit in a real folder there (some C builds see through links), so
# cargo unpacks them from the local download cache into $neutral\cargo\registry\src.
New-Item -ItemType Directory -Force "$neutral\cargo\registry\src" | Out-Null
# This computer's own cargo settings (where its build tools live) come along.
if (Test-Path "$env:USERPROFILE\.cargo\config.toml") { Copy-Item -Force "$env:USERPROFILE\.cargo\config.toml" "$neutral\cargo\config.toml" }
$links = @(@{ at = "$neutral\src"; to = $root },
           @{ at = "$neutral\cargo\registry\index"; to = "$env:USERPROFILE\.cargo\registry\index" },
           @{ at = "$neutral\cargo\registry\cache"; to = "$env:USERPROFILE\.cargo\registry\cache" })
foreach ($link in $links) {
  if (-not (Test-Path $link.at)) { New-Item -ItemType Junction -Path $link.at -Target $link.to | Out-Null }
}
$sysroot = (rustc --print sysroot).Trim()
$env:CARGO_HOME = "$neutral\cargo"
$env:RUSTFLAGS = "--remap-path-prefix=$neutral\cargo\registry\src=crates --remap-path-prefix=$neutral\cargo\git\checkouts=git --remap-path-prefix=$neutral\src=quiet-type --remap-path-prefix=$sysroot=rust"
Push-Location "$neutral\src"
cargo build --release --bin mello --locked --offline --target-dir "$neutral\src\target\dist"
$built = $LASTEXITCODE
Pop-Location
Remove-Item Env:CARGO_HOME, Env:RUSTFLAGS
if ($built -ne 0) { throw 'cargo build failed' }
$version = (Get-Item 'target\dist\release\mello.exe').VersionInfo.ProductVersion
if (-not $version) { throw 'mello.exe has no version (assets\quiet-type.rc)' }

# 2. The licence of every library inside it.
$out = 'target\installer'
New-Item -ItemType Directory -Force $out | Out-Null
python -I scripts\notices.py "$out\THIRD-PARTY-NOTICES.txt"
if ($LASTEXITCODE -ne 0) { throw 'notices failed' }

# 3. Microsoft's C++ runtime DLLs, from the build tools' redistributable folder.
$crt = Get-ChildItem 'C:\Program Files*\Microsoft Visual Studio' -Recurse -Directory -Filter 'Microsoft.VC14*.CRT' -ErrorAction SilentlyContinue |
  Where-Object { $_.FullName -match '\\x64\\' -and $_.FullName -notmatch 'onecore|debug' } |
  Sort-Object FullName -Descending | Select-Object -First 1
if (-not $crt) { throw 'Visual C++ redistributable folder not found' }
Remove-Item -Recurse -Force "$out\crt" -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$out\crt" | Out-Null
Copy-Item "$($crt.FullName)\msvcp140*.dll", "$($crt.FullName)\vcruntime140*.dll" "$out\crt"

# The engine: the files of llama.cpp's own Windows (Vulkan) release b13649, put in
# target\release\engine once by hand or by the build workflow.
$engine = 'target\release\engine'
if (-not (Test-Path "$engine\llama-server.exe")) { throw "The engine is missing: $engine\llama-server.exe" }
Remove-Item -Recurse -Force "$out\engine" -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$out\engine" | Out-Null
Copy-Item "$engine\*.dll", "$engine\llama-server.exe" "$out\engine"

# 4. The installer.
$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") |
  Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 (ISCC.exe) not found' }
& $iscc /Q "/DAppVersion=$version" installer\quiet-type.iss
if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed' }

# 5. Its fingerprint, for the download page.
$setup = Get-Item "$out\QuietType-$version-x64-setup.exe"
$hash = (Get-FileHash $setup.FullName -Algorithm SHA256).Hash.ToLower()
# Unix line endings, so `sha256sum -c` reads them too. SHA256SUMS.txt is published with the release.
$line = "$hash  $($setup.Name)`n"
[IO.File]::WriteAllText("$($setup.FullName).sha256", $line)
[IO.File]::WriteAllText((Join-Path (Resolve-Path $out) 'SHA256SUMS.txt'), $line)
"Built $($setup.Name) ($([math]::Round($setup.Length / 1MB, 1)) MB)"
"SHA-256 $hash"

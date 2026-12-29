# Run on Windows with Rust and Inno Setup 6 installed. Makes the installer in dist.
$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot\.."
cargo build --release --locked
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "(.+?)"').Groups[1].Value
$iscc = @("${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe", "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe") |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is missing: winget install JRSoftware.InnoSetup' }
& $iscc /Q "/DVersion=$version" packaging\windows.iss
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Write-Output "Made dist\SloppCrop-$version-windows-setup.exe"

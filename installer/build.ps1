# Builds target/installer/Deskwing-Setup.exe. Needs Inno Setup 6.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$version = [regex]::Match((Get-Content -Raw "$root/Cargo.toml"), '(?m)^version = "(.+)"').Groups[1].Value
$compiler = @("${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe") |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $compiler) { throw 'Inno Setup 6 is missing: https://jrsoftware.org/isdl.php' }

cargo build --release --locked --bin deskwing --manifest-path "$root/Cargo.toml"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
& $compiler /Qp "/DVersion=$version" "$PSScriptRoot/deskwing.iss"
exit $LASTEXITCODE

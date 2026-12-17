# Invoke the project-local toolchain in a child PowerShell process.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$env:CARGO_HOME = Join-Path $root 'local/cargo'
$env:RUSTUP_HOME = Join-Path $root 'local/rustup'
$env:CARGO_TARGET_DIR = Join-Path $root 'local/target'
$env:RUSTUP_NO_UPDATE_CHECK = '1'
$env:Path = "$(Join-Path $env:CARGO_HOME 'bin');$env:Path"
Set-Location -LiteralPath $root
& (Join-Path $env:CARGO_HOME 'bin/cargo.exe') @args
exit $LASTEXITCODE

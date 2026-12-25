# Stages Telegram's engine for Windows and builds its Rust library.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
python -B "$env:TREE\tools\engine\stage.py" $env:TELEGRAM_ENGINE
Set-Location "$env:TELEGRAM_ENGINE\native"
cargo build --release
# What only the build of the engine needed doesn't have to be kept for the next run.
Remove-Item -Recurse -Force "$env:TELEGRAM_ENGINE\cache", target\release\deps, target\release\build, target\release\incremental -ErrorAction SilentlyContinue

# Builds Telegram.exe and puts everything it needs into out/app. A short drive keeps the link command within the limit of Windows.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$flags = '--package-path', "$env:TREE\packages\TelegramHost", '--manifest-cache', 'none', '--configuration', 'debug', '--scratch-path', 'Z:\'
New-Item -ItemType Directory -Force "$env:ROOT\b" | Out-Null
subst Z: "$env:ROOT\b"
swift build @flags --product Telegram -Xcxx -D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH
$built = (swift build @flags --show-bin-path 2>$null | Select-Object -Last 1).Trim()
python -B windows/collect.py $env:TREE $env:TELEGRAM_ENGINE $built $env:CLIENT_CALLS_LIBRARY out/app
Get-PSDrive -PSProvider FileSystem | Where-Object Name -in 'C', 'D' | ForEach-Object { "$($_.Name): $([math]::Round($_.Free / 1GB)) GB free" }

# Builds Telegram.exe with the small repairs of windows/patches and puts everything it needs into out/app. A short drive keeps the link command within the limit of Windows.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$flags = '--package-path', "$env:TREE\packages\TelegramHost", '--manifest-cache', 'none', '--configuration', 'debug', '--scratch-path', 'Z:\'
$patches = [ordered]@{ 'widget-render' = $env:TREE; 'widget-sandbox' = "$env:TREE\third-party\widget-sandbox" }
foreach ($name in $patches.Keys) {
    $file = Resolve-Path "windows/patches/$name.patch"
    $PSNativeCommandUseErrorActionPreference = $false
    git -C $patches[$name] apply --check $file
    $fits = $LASTEXITCODE -eq 0
    $PSNativeCommandUseErrorActionPreference = $true
    if ($fits) { git -C $patches[$name] apply $file; "$name is patched" } else { "::warning::$name.patch no longer fits, the build goes on without it" }
}
New-Item -ItemType Directory -Force "$env:ROOT\b" | Out-Null
subst Z: "$env:ROOT\b"
# One step can still hold a file that another one has to touch, so a build that failed goes on where it stopped.
foreach ($attempt in 1..3) {
    $PSNativeCommandUseErrorActionPreference = $attempt -eq 3
    swift build @flags --product Telegram -Xcxx -D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH
    if ($LASTEXITCODE -eq 0) { break }
}
$PSNativeCommandUseErrorActionPreference = $true
$built = (swift build @flags --show-bin-path 2>$null | Select-Object -Last 1).Trim()
python -B windows/collect.py $env:TREE $env:TELEGRAM_ENGINE $built $env:CLIENT_CALLS_LIBRARY out/app
Get-PSDrive -PSProvider FileSystem | Where-Object Name -in 'C', 'D' | ForEach-Object { "$($_.Name): $([math]::Round($_.Free / 1GB)) GB free" }

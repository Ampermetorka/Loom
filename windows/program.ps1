# Builds Telegram.exe with the small repairs of windows/patches and puts everything it needs into out/app. A short drive keeps the link command within the limit of Windows. One call is one try, the next one goes on where it stopped.
param([int]$Try = 1, [int]$Minutes = 160)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$flags = '--package-path', "$env:TREE\packages\TelegramHost", '--manifest-cache', 'none', '--configuration', 'debug', '--scratch-path', 'Z:\'
$log = New-Item -ItemType Directory -Force "out/log/$Try"
if ($Try -eq 1) {
    $patches = [ordered]@{ 'widget-render' = $env:TREE; 'widget-sandbox' = "$env:TREE\third-party\widget-sandbox" }
    foreach ($name in $patches.Keys) {
        $file = Resolve-Path "windows/patches/$name.patch"
        $PSNativeCommandUseErrorActionPreference = $false
        git -C $patches[$name] apply --check $file
        $fits = $LASTEXITCODE -eq 0
        $PSNativeCommandUseErrorActionPreference = $true
        if ($fits) { git -C $patches[$name] apply $file; "$name is patched" } else { "::warning::$name.patch no longer fits, the build goes on without it" }
    }
}
New-Item -ItemType Directory -Force "$env:ROOT\b" | Out-Null
if (-not (Test-Path Z:\)) { subst Z: "$env:ROOT\b" }
# What the build does is written down every minute. A build that writes nothing and hardly uses the processor for ten minutes stands still, and its try ends.
$build = Start-Process swift -ArgumentList (@('build') + $flags + '--product', 'Telegram', '-Xcxx', '-D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH') -NoNewWindow -PassThru -RedirectStandardOutput "$log/build.txt" -RedirectStandardError "$log/errors.txt"
$null = $build.Handle
$end = (Get-Date).AddMinutes($Minutes)
$quiet = 0; $size = 0; $used = 0
while (-not $build.WaitForExit(60000) -and (Get-Date) -lt $end -and $quiet -lt 10) {
    $newSize = (Get-Item "$log/build.txt").Length
    $newUsed = (Get-Process | Where-Object Name -match '^(swift|SWB|clang|lld|cl$|link$|python|loom)' | Measure-Object CPU -Sum).Sum
    $quiet = if ($newSize -eq $size -and [math]::Abs($newUsed - $used) -lt 5) { $quiet + 1 } else { 0 }
    $size = $newSize; $used = $newUsed
    $busy = Get-Process | Where-Object CPU | Sort-Object CPU -Descending | Select-Object -First 6 | ForEach-Object { "$($_.Name) $([int]$_.CPU)" }
    $step = Get-Content "$log/build.txt" -Tail 40 | Select-String '\[\d+/\d+\]' | Select-Object -Last 1
    "$(Get-Date -Format HH:mm) $($step.Matches.Value) | $($busy -join ', ') | $([int]((Get-PSDrive D).Free / 1GB)) GB free, $quiet minutes quiet" | Tee-Object -Append "$log/progress.txt"
}
$done = $build.HasExited -and $build.ExitCode -eq 0
if (-not $done) {
    Get-CimInstance Win32_Process | Where-Object Name -match 'swift|SWB|clang|lld|link|python|loom' | ForEach-Object { "$($_.ProcessId) $($_.ParentProcessId) $($_.Name) $($_.CommandLine)" } | Out-File "$log/processes.txt"
    if (-not $build.HasExited) { $PSNativeCommandUseErrorActionPreference = $false; taskkill /T /F /PID $build.Id | Out-Null; $PSNativeCommandUseErrorActionPreference = $true }
    Get-Process | Where-Object Name -match '^(swift|SWB|clang|lld)' | Stop-Process -Force -ErrorAction SilentlyContinue
    Get-Content "$log/build.txt", "$log/errors.txt" | Select-String 'error' | Select-Object -Last 20
    throw "Try $Try ended without the program"
}
$built = (swift build @flags --show-bin-path 2>$null | Select-Object -Last 1).Trim()
python -B windows/collect.py $env:TREE $env:TELEGRAM_ENGINE $built $env:CLIENT_CALLS_LIBRARY out/app

# Starts the app with its made-up sample account, takes a picture of each screen and one of the real window on the desktop.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$program = (Resolve-Path Telegram/Telegram.exe).Path
$shots = (New-Item -ItemType Directory -Force shots).FullName
$sample = (New-Item -ItemType Directory -Force "$env:RUNNER_TEMP\sample").FullName
Copy-Item windows/sample.cmd Telegram
$env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
$failed = @()

# Starts the app with its own data folder and keeps what it says in a log.
function Start-App([string]$name, [string[]]$steps) {
    $common = '--root', "$env:RUNNER_TEMP\root-$name", '--sample', $sample, '--size', '1100x720'
    Start-Process $program -ArgumentList ($common + $steps) -PassThru -RedirectStandardOutput "$shots\$name.out.txt" -RedirectStandardError "$shots\$name.log.txt"
}

foreach ($shot in Get-Content -Raw windows/shots.json | ConvertFrom-Json) {
    $app = Start-App $shot.name ($shot.steps + '--shot' + "$shots\$($shot.name).png")
    $null = $app.Handle
    $ended = $app.WaitForExit(120000)
    if (-not $ended) { $app.Kill() }
    $good = $ended -and $app.ExitCode -eq 0 -and (Test-Path "$shots\$($shot.name).png")
    "$($shot.name): $(if (-not $ended) { 'did not end' } else { 'exit {0} (0x{0:X8})' -f $app.ExitCode })"
    if (-not $good) { $failed += $shot.name; Get-Content "$shots\$($shot.name).log.txt" -Tail 25 }
}

$app = Start-App 'desktop' @('--day')
Start-Sleep 25
if ($app.HasExited) {
    $failed += 'desktop'
    'the window closed by itself'
    Get-Content "$shots\desktop.log.txt" -Tail 25
} else {
    $screen = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = [Drawing.Bitmap]::new($screen.Width, $screen.Height)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen($screen.Location, [Drawing.Point]::Empty, $screen.Size)
    $picture.Save("$shots\desktop.png")
    "desktop: window '$($app.MainWindowTitle)' on a screen of $($screen.Width)x$($screen.Height)"
    $app.Kill()
}
if ($failed) { throw "failed: $($failed -join ', ')" }

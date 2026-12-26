# Starts the app with its made-up sample account, takes a picture of each screen of shots.json in the ordinary look and in the Telegram Desktop skin, and films the real window.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace Native -Name Mouse -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, int data, UIntPtr extra);
[DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr window, ref System.Drawing.Point point);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int w, int h, uint flags);
'@ -ReferencedAssemblies System.Drawing.Primitives
$program = (Resolve-Path Telegram/Telegram.exe).Path
$shots = (New-Item -ItemType Directory -Force shots).FullName
$sample = (Resolve-Path windows/sample).Path
$list = Get-Content -Raw windows/shots.json | ConvertFrom-Json
$env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
$failed = @()

# Starts the app with a data folder and keeps what it says in a log.
function Start-App([string]$name, [string]$root, [string]$size, [string[]]$steps) {
    $app = Start-Process $program -ArgumentList (@('--root', $root, '--sample', $sample, '--size', $size) + $steps) -PassThru -RedirectStandardOutput "$shots\$name.out.txt" -RedirectStandardError "$shots\$name.log.txt"
    $null = $app.Handle
    $app
}

# Takes the pictures of one list, three at a time. Each has its own copy of the data folder when there is one.
function Save-Pictures($group, [string]$from) {
    for ($at = 0; $at -lt $group.Count; $at += 3) {
        $running = foreach ($shot in $group[$at..([math]::Min($at + 2, $group.Count - 1))]) {
            $root = "$env:RUNNER_TEMP\root-$($shot.name)"
            if ($from) { Copy-Item -Recurse $from $root }
            @{ shot = $shot; app = Start-App $shot.name $root $shot.size ($shot.steps + '--shot' + "$shots\$($shot.name).png") }
        }
        foreach ($one in $running) {
            if (-not $one.app.WaitForExit(120000)) { $one.app.Kill(); "$($one.shot.name): did not end" } else { "$($one.shot.name): exit $($one.app.ExitCode)" }
            if (-not (Test-Path "$shots\$($one.shot.name).png")) { $script:failed += $one.shot.name; Get-Content "$shots\$($one.shot.name).log.txt" -Tail 12 }
        }
    }
}

# Presses the left button at a point of the window's content.
function Send-Click($app, [int]$x, [int]$y) {
    $point = [Drawing.Point]::new($x, $y)
    $null = [Native.Mouse]::ClientToScreen($app.MainWindowHandle, [ref]$point)
    $null = [Native.Mouse]::SetCursorPos($point.X, $point.Y); Start-Sleep -Milliseconds 150
    [Native.Mouse]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60; [Native.Mouse]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
}

# Films the whole screen for some seconds while the steps run.
function Save-Film($app, [string]$name, [int]$seconds, [scriptblock]$steps) {
    $film = Start-Process $env:FFMPEG -ArgumentList '-loglevel', 'error', '-y', '-f', 'gdigrab', '-framerate', '30', '-t', $seconds, '-i', 'desktop', '-c:v', 'libx264', '-preset', 'ultrafast', '-crf', '20', '-pix_fmt', 'yuv420p', "$shots\$name.mp4" -PassThru -NoNewWindow
    Start-Sleep 1
    & $steps $app
    if (-not $film.WaitForExit(($seconds + 20) * 1000)) { $film.Kill() }
}

# Starts the real window and waits until it is there.
function Open-Window([string]$name, [string]$root, [string[]]$steps, [int]$seconds) {
    $app = Start-App $name $root '960x660' $steps
    Start-Sleep $seconds
    $app.Refresh()
    if ($app.HasExited) { $script:failed += $name; "$($name): the window closed by itself"; Get-Content "$shots\$name.log.txt" -Tail 25; return $null }
    $null = [Native.Mouse]::SetWindowPos($app.MainWindowHandle, [IntPtr]::Zero, 10, 10, 0, 0, 1)
    $null = [Native.Mouse]::SetForegroundWindow($app.MainWindowHandle)
    $app
}

if (Test-Path out/helpers) { Get-ChildItem out/helpers -Directory | ForEach-Object { Copy-Item "$($_.FullName)\*" Telegram -Recurse -Force }; Get-ChildItem Telegram -Filter *Service.exe | ForEach-Object Name }
Save-Pictures $list.builtin ''

$app = Open-Window 'film1' "$env:RUNNER_TEMP\root-film" @('--day') 25
if ($app) {
    Save-Film $app 'film1' 24 {
        param($app)
        Send-Click $app 150 194; Start-Sleep 3; Send-Click $app 150 124; Start-Sleep 2; Send-Click $app 150 264; Start-Sleep 3
        1..14 | ForEach-Object { [Native.Mouse]::mouse_event(0x800, 0, 0, 120, [UIntPtr]::Zero); Start-Sleep -Milliseconds 80 }
        Start-Sleep 2; Send-Click $app 150 65; Start-Sleep 1; [Windows.Forms.SendKeys]::SendWait('lab'); Start-Sleep 3; [Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 2
    }
    $app.Kill()
}

# The skin is chosen once in the real window. Its screens are compiled in the background, so the window stays open for a while.
$skin = "$env:RUNNER_TEMP\root-skin"
$app = Open-Window 'skin' $skin @('--day', '--open', 'settings.skins') 45
if ($app) {
    Save-Film $app 'skin' 12 { param($app) Send-Click $app 640 115; Start-Sleep 6 }
    Start-Sleep 150
    Save-Film $app 'skin2' 34 {
        param($app)
        Send-Click $app 150 147; Start-Sleep 3; Send-Click $app 27 27; Start-Sleep 3; Send-Click $app 150 176; Start-Sleep 4; [Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 2
        Send-Click $app 200 27; Start-Sleep 1; [Windows.Forms.SendKeys]::SendWait('lab'); Start-Sleep 4; [Windows.Forms.SendKeys]::SendWait('{ESC}{ESC}'); Start-Sleep 2
        Send-Click $app 27 27; Start-Sleep 2; Send-Click $app 150 235; Start-Sleep 4
    }
    $app.CloseMainWindow() | Out-Null
    if (-not $app.WaitForExit(15000)) { $app.Kill() }
    Save-Pictures $list.skin $skin
}
Remove-Item "$shots\*.out.txt"
if ($failed) { "::warning::failed: $($failed -join ', ')" }

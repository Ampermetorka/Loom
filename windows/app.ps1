# Builds the parts of the app one after another: engine, window, program, collect.
param([Parameter(Mandatory)][ValidateSet('engine', 'window', 'program', 'collect')][string]$part)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$engine = "$env:ROOT\e"
$stub = "$env:ROOT\s"
$window = "$env:TREE\packages\Loom\Devkit\gpui"
$env:TELEGRAM_ENGINE = $engine
$env:LOOM_HOST_LIBRARY = "$window\target\release".Replace('\', '/')
$env:CLIENT_CALLS_LIBRARY = $stub.Replace('\', '/')
$flags = '--package-path', "$env:TREE\packages\TelegramHost", '--manifest-cache', 'none', '--configuration', 'debug', '--scratch-path', 'Z:\'

# Makes the import library of call_engine.dll from its header, and a silent stand-in for a run without the real one.
function New-CallStub {
    New-Item -ItemType Directory -Force $stub | Out-Null
    $header = Get-Content -Raw "$env:TREE\packages\TelegramCallsCore\Sources\CCallEngine\include\call_engine.h"
    $names = [regex]::Matches($header, '\b(call_engine_\w+)\s*\(').ForEach({ $_.Groups[1].Value }) | Sort-Object -Unique
    "$($names.Count) functions of the call library"
    $code = $names | ForEach-Object { if ($_ -eq 'call_engine_version') { "const char *$_(void) { return `"`"; }" } else { "long long $_(void) { return 0; }" } }
    Set-Content "$stub\call_engine.c" $code
    Set-Content "$stub\call_engine.def" (@('LIBRARY call_engine.dll', 'EXPORTS') + $names)
    clang -shared -fuse-ld=lld -O1 -o "$stub\call_engine.dll" "$stub\call_engine.c" "-Wl,/def:$stub\call_engine.def,/implib:$stub\call_engine.lib"
}

switch ($part) {
    'engine' {
        python -B "$env:TREE\tools\engine\stage.py" $engine
        Push-Location "$engine\native"
        cargo build --release
        Pop-Location
    }
    'window' {
        Push-Location $window
        cargo rustc --locked --release --lib --crate-type cdylib --features capture
        Copy-Item target\release\loom_gpui.dll.lib target\release\loom_gpui.lib
        Pop-Location
        New-CallStub
    }
    'program' {
        New-Item -ItemType Directory -Force "$env:ROOT\b" | Out-Null
        subst Z: "$env:ROOT\b"
        swift build @flags --product Telegram -Xcxx -D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH
    }
    'collect' {
        $built = swift build @flags --show-bin-path
        python -B windows/collect.py $env:TREE $engine $built.Trim() $stub out/app
    }
}
Get-PSDrive -PSProvider FileSystem | Where-Object Name -in 'C', 'D' | ForEach-Object { "$($_.Name): $([math]::Round($_.Free / 1GB)) GB free" }

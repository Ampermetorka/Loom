# Builds the library that draws the window, and a stand-in for the call library to link with.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Push-Location "$env:TREE\packages\Loom\Devkit\gpui"
cargo rustc --locked --release --lib --crate-type cdylib --features capture
Copy-Item target\release\loom_gpui.dll.lib target\release\loom_gpui.lib
Pop-Location

# The import library comes from the header. The stand-in does nothing and serves only a run without the real library.
$stub = $env:CLIENT_CALLS_LIBRARY
New-Item -ItemType Directory -Force $stub | Out-Null
$header = Get-Content -Raw "$env:TREE\packages\TelegramCallsCore\Sources\CCallEngine\include\call_engine.h"
$names = [regex]::Matches($header, '\b(call_engine_\w+)\s*\(').ForEach({ $_.Groups[1].Value }) | Sort-Object -Unique
"$($names.Count) functions of the call library"
$code = $names | ForEach-Object { if ($_ -eq 'call_engine_version') { "const char *$_(void) { return `"`"; }" } else { "long long $_(void) { return 0; }" } }
Set-Content "$stub/call_engine.c" $code
Set-Content "$stub/call_engine.def" (@('LIBRARY call_engine.dll', 'EXPORTS') + $names)
clang -shared -fuse-ld=lld -O1 -o "$stub/call_engine.dll" "$stub/call_engine.c" "-Wl,/def:$stub/call_engine.def,/implib:$stub/call_engine.lib"

# Builds call_engine.dll with the project's own script. Only the tools that it names stay on PATH.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
choco install nasm make --yes --no-progress --limit-output
python -m pip install --quiet meson
$scripts = python -c "import sysconfig; print(sysconfig.get_path('scripts'))"
$kept = $env:PATH -split ';' | Where-Object { $_ -and $_ -notmatch 'Strawberry|mingw|msys|LLVM' }
$env:PATH = (@($kept) + $scripts + 'C:\Program Files\NASM' + 'C:\Program Files\LLVM\bin') -join ';'
python -B "$env:TREE\core-xprojects\calls\calls_windows.py" "$env:ROOT\c"
New-Item -ItemType Directory -Force out/calls | Out-Null
Copy-Item "$env:ROOT\c\x64\lib\call_engine.dll" out/calls

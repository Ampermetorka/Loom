# Checks out the branch or commit named in source.txt on the drive with the most room and writes down what the finished parts depend on.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
swift --version
Get-PSDrive -PSProvider FileSystem | Format-Table Name, @{ Name = 'FreeGB'; Expression = { [math]::Round($_.Free / 1GB) } } | Out-String
$drive = (Get-PSDrive -PSProvider FileSystem | Where-Object Name -in 'C', 'D' | Sort-Object Free -Descending | Select-Object -First 1).Name
$root = "${drive}:\w"
$tree = "$root\t"
$ios = "$tree\submodules\telegram-ios"
$repository, $branch = (Get-Content source.txt -First 1).Trim() -split '\s+'
git config --global core.longpaths true
git config --global core.symlinks true
git config --global core.autocrlf false
git config --global url.https://github.com/.insteadOf git@github.com:
New-Item -ItemType Directory -Force $tree | Out-Null
git -C $tree init --quiet
git -C $tree remote add origin "https://github.com/$repository.git"
git -C $tree fetch --quiet --depth 1 origin $branch
git -C $tree checkout --quiet FETCH_HEAD
$commit = git -C $tree rev-parse HEAD
"$repository $branch is $commit"
git -C $tree submodule --quiet update --init --depth 1 -- packages/Loom
git clone --quiet --filter=blob:none --single-branch --branch loom-macos-pin https://github.com/TelegramMessenger/Telegram-iOS.git $ios
if ($env:GITHUB_JOB -eq 'calls') {
    git -C $tree config submodule.submodules/tg_owt.url https://github.com/macosswift/tg_owt.git
    git -C $tree config submodule.submodules/tgcalls.url https://github.com/TelegramMessenger/tgcalls.git
    git -C $tree submodule --quiet update --init -- submodules/tg_owt submodules/tgcalls
    git -C $ios submodule --quiet update --init -- third-party/td/td
} else {
    git -C $tree submodule --quiet update --init --depth 1 -- third-party/widget-sandbox
    git -C $ios submodule --quiet update --init -- third-party/mtproto-engine
}
$engine = git -C $ios rev-parse HEAD

# Names a state of some folders, so that a finished part is used again only while its sources stay the same.
function Get-Stamp([string[]]$folders) {
    $bytes = [Text.Encoding]::UTF8.GetBytes(((git -C $tree ls-tree HEAD @folders) -join "`n") + $engine)
    [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)).Substring(0, 16)
}

$window = "$tree\packages\Loom\Devkit\gpui\target\release"
$values = [ordered]@{
    ROOT = $root
    TREE = $tree
    PYTHONUTF8 = '1'
    TELEGRAM_ENGINE = "$root\e"
    LOOM_HOST_LIBRARY = $window.Replace('\', '/')
    CLIENT_CALLS_LIBRARY = "$root\s".Replace('\', '/')
    APP_STAMP = "$commit-$($engine.Substring(0, 9))"
    CALLS_STAMP = Get-Stamp 'core-xprojects/calls', 'submodules/tg_owt', 'submodules/tgcalls', 'packages/TelegramCallsCore/Sources/CCallEngine', 'packages/CallsMediaIsolation/Sources/CCallParts'
    ENGINE_STAMP = Get-Stamp 'tools/engine', 'packages/PlatformServices'
    WINDOW_STAMP = Get-Stamp 'packages/Loom', 'packages/TelegramCallsCore/Sources/CCallEngine'
}
foreach ($name in $values.Keys) { Add-Content $env:GITHUB_ENV "$name=$($values[$name])" }
Add-Content $env:GITHUB_ENV 'WINDOW_PATHS<<END', "$window\loom_gpui.*", "$root\s", 'END'

#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
root=$(cd ../../../../.. && pwd)
out="${LANE_DIR:?}"
host="$out/host"
product="$out/tgbuild/out/Products/Debug/Telegram gpui.app"
bin="$out/bin"
export RUSTUP_TOOLCHAIN=1.100.0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=8
export CARGO_PROFILE_RELEASE_OPT_LEVEL=1 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=128 CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_DEBUG=0
export SWIFTPM_MAX_CONCURRENT_OPERATIONS=6 SWIFTPM_MODULECACHE_OVERRIDE="$out/mod" CLANG_MODULE_CACHE_PATH="$out/mod"
export TG_ISOLATED_PROFILE="phone-lab-${FW_LANE:-local}" PATH="$bin:$HOME/.cargo/bin:$PATH"
unset CARGO_TARGET_DIR TELEGRAM_API_ID TELEGRAM_API_HASH
ulimit -n 4096
case "${1:-}" in
build)
    if [[ ! -d "$host" ]]; then
        mkdir -p "$host" "$bin"
        git -C "$root" archive HEAD packages rust tools skins Telegram-Mac buildbox configurations Resources third-party Telegram.xcodeproj Telegram-Mac.xcworkspace | tar xf - -C "$host"
        mkdir -p "$host/packages/Loom"
        git -C "$root/packages/Loom" rev-parse HEAD >"$host/loom-revision"
        git -C "$root/packages/Loom" archive HEAD | tar xf - -C "$host/packages/Loom"
        for f in submodules core-xprojects; do ln -s "$root/$f" "$host/$f"; done
        git -C "$root" ls-files -s -- third-party tools/agent-harness | awk '$1=="160000"{print $4}' | while read -r f; do
            test -d "$root/$f" || continue
            rmdir "$host/$f"
            ln -s "$root/$f" "$host/$f"
        done
        cp -cR "$root/packages/WalletEngine/wallet_engineFFI.xcframework" "$host/packages/WalletEngine/"
        cp -cR "$root/packages/WalletEngine/Sources" "$host/packages/WalletEngine/"
        cat >"$bin/swift" <<'SWIFT'
#!/bin/bash
case "$1" in
build|test|run|package) tool=$1; shift; exec /usr/bin/swift "$tool" --disable-sandbox --cache-path "$LANE_DIR/swcache" "$@" ;;
*) exec /usr/bin/swift "$@" ;;
esac
SWIFT
        chmod +x "$bin/swift"
        sed -i '' 's/"--manifest-cache", "none"/"--manifest-cache", "local"/g' "$host/packages/TelegramHost/build.py"
    fi
    sed -i '' '/^let portablePackages:/s/= portableOnly ?/= true ?/; /^let portableProducts:/s/= portableOnly ?/= true ?/' "$host/packages/OnDeviceSpeech/Package.swift"
    if [[ ! -e "$out/engine/Package.swift" ]]; then
        (cd "$root" && python3 -B tools/engine/stage.py "$out/engine" --jobs 6)
        sed -i '' "s|$root/packages/|$host/packages/|g" "$out/engine/Package.swift"
    fi
    python3 -B headless.py "$host"
    (cd "$host" && cargo metadata --manifest-path rust/app/Cargo.toml --offline --format-version 1 >/dev/null)
    (cd "$host" && nice -n 8 python3 -Bu packages/TelegramHost/build.py --configuration debug --engine "$out/engine" --scratch "$out/tgbuild" --sample-account --jobs 8)
    python3 -B app_services.py
    ;;
relink)
    cd "$host"
    python3 -B "$root/packages/Loom/Devkit/android/lab/headless.py" "$host" "${2:?pass a Loom commit}" "${3:-}"
    target=packages/Loom/Devkit/gpui/target
    cargo rustc --release --offline --lib --manifest-path rust/window/Cargo.toml --target-dir "$target" -- -C link-arg=-Wl,-install_name,@rpath/libloom_gpui.dylib
    framework="$product/Contents/Frameworks/libloom_gpui.dylib"
    test -f "$framework" || framework=$(find "$out/tgbuild" -path '*/Telegram gpui.app/Contents/Frameworks/libloom_gpui.dylib' -print -quit)
    test -n "$framework"
    cp "$target/release/libloom_gpui.dylib" "$framework"
    codesign --force --sign - "$framework"
    codesign --force --sign - "${framework%/Contents/*}"
    ;;
history-fling|list-fling)
    export LAB_RUN
    LAB_RUN=$(mktemp -d "$out/$1.XXXXXX")
    echo "$LAB_RUN"
    printf '%s' "$1" >"$LAB_RUN/scene"
    if [[ "${LAB_TRACE:-0}" == 1 ]]; then export TG_HISTORY_TRACE_FILE="$LAB_RUN/history.log"; fi
    export TG_OFFLINE_SEED_ONLINE=1 TG_OFFLINE_SEED_CHATS=500 TG_OFFLINE_SEED_TABS=1 TG_OFFLINE_SEED_MESSAGES=1 TG_OFFLINE_SEED_STORIES=1 TG_OFFLINE_SEED_PHONE=1
    export SWIFT_DETERMINISTIC_HASHING=1
    unset TG_OFFLINE_SEED_STRESS TG_OFFLINE_SEED_STRESS_PEER
    if [[ "$1" == history-fling ]]; then unset TG_OFFLINE_SEED_CHATS; export TG_OFFLINE_SEED_STRESS=1200 TG_OFFLINE_SEED_STRESS_RATE=0; fi
    PYTHONPATH="$root/tools/stress-chat" python3 -B -c 'import os,fixtures; from pathlib import Path; fixtures.prepare(Path(os.environ["LANE_DIR"])/"stress",fixtures.history(1200))'
    app="$product/Contents/MacOS/Telegram"
    test -f "$app" || app=$(find "$out/tgbuild" -path '*/Telegram gpui.app/Contents/MacOS/Telegram' -print -quit)
    [[ -x "$app" ]] && grep -aq LAB_RUN "$(dirname "$app")/../Frameworks/libloom_gpui.dylib" || { echo "Run app-headless.sh build first" >&2; exit 1; }
    for name in ImageDecodeService LottieRenderService MediaDecodeService AudioDecodeService; do
        test -x "$(dirname "$app")/../XPCServices/$name.xpc/Contents/MacOS/$name" || { echo "Missing $name" >&2; exit 1; }
    done
    CFFIXED_USER_HOME="$LAB_RUN" HOME="$LAB_RUN" "$app" --root "$LAB_RUN/data" --sample "$out/stress" --size 400x800 --glass gpui --day >"$LAB_RUN/trace.log" 2>&1
    python3 -B read.py "$LAB_RUN/result.json"
    ;;
*) echo 'usage: bash app-headless.sh build|relink COMMIT [DELTA_BASE]|history-fling|list-fling' >&2; exit 2;;
esac

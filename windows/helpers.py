"""Builds the small programs that compile skins and draw animations and pictures beside Telegram.exe, with the functions of the project's own build.py. One that fails doesn't stop the others."""
import os
import subprocess
import sys
from pathlib import Path

tree, output = (Path(argument).resolve() for argument in sys.argv[1:3])
sys.dont_write_bytecode = True
sys.path.insert(0, str(tree / "packages/TelegramHost"))
import build

HELPERS = [("LoomCompilerXPC", "LoomCompileService"), ("LoomCompilerXPC", "LoomAssetService"), ("TelegramXPC", "LottieRenderService"), ("ImageDecodeXPC", "ImageDecodeService")]
output.mkdir(parents=True, exist_ok=True)
failed = []
for package, name in HELPERS:
    try:
        if name == "LottieRenderService":
            build.rust_library("tlottie/build.sh", "tlottie", "submodules/tlottie")
        if name == "ImageDecodeService":
            build.rust_library("loom-media/build.sh", "loom_media", "packages/Loom/Devkit/media")
        build.build_helper(package, name, output / name, os.cpu_count())
        print(f"{name} is ready", flush=True)
    except (subprocess.CalledProcessError, OSError, SystemExit) as reason:
        failed.append(name)
        print(f"::warning::{name} failed: {reason}", flush=True)
sys.exit("nothing was built" if len(failed) == len(HELPERS) else 0)

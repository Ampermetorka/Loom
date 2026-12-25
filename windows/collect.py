"""Puts Telegram.exe, its data and every library it needs into one folder that runs without Swift and Visual Studio."""
import os
import plistlib
import shutil
import subprocess
import sys
from pathlib import Path

tree, engine, built, stub, output = (Path(argument).resolve() for argument in sys.argv[1:6])
host = tree / "packages/TelegramHost"
sys.dont_write_bytecode = True
sys.path[:0] = [str(host), str(tree / "tools/package-app")]
from package import app_information, collect_runtime, system_folder, visual_cpp_folders


def data_files():
    """Lists the same data that build.py of the project puts beside the program."""
    resources = tree / "Resources"
    yield from (resources / "tgs").rglob("*.tgs")
    for folder in ("notifies", "premium", "sounds"):
        yield from (resources / folder).glob("[!.]*")
    for name in ("PhoneCountries.txt", "builtin-wallpaper-svg", "mime-types.txt", "countries"):
        yield resources / "data" / name
    yield tree / "Telegram-Mac/en.lproj"
    yield tree / "Telegram-Mac/Assets.xcassets/AppIcon.appiconset/Logo_64.png"


output.mkdir(parents=True, exist_ok=True)
libraries = [*built.glob("*.dll"), tree / "packages/Loom/Devkit/gpui/target/release/loom_gpui.dll", stub / "call_engine.dll", *(engine / "native/target/release").glob("*.dll")]
for file in [built / "Telegram.exe", *libraries, *built.glob("*.resources"), *built.glob("*.bundle"), *data_files()]:
    if file.is_dir():
        shutil.copytree(file, output / file.name, dirs_exist_ok=True)
    else:
        shutil.copy2(file, output / file.name)
(output / "Info.plist").write_bytes(plistlib.dumps(app_information(host, "Debug")))
program = output / "Telegram.exe"
print(f"Telegram.exe has {program.stat().st_size >> 20} MB")
subprocess.run(["llvm-strip", "--strip-debug", str(program)], check=True)
print(f"and {program.stat().st_size >> 20} MB without debug information")
collect_runtime(output, "x64", [Path(folder) for folder in os.environ["PATH"].split(os.pathsep) if folder], visual_cpp_folders("x64"), system_folder())
print(f"{sum(1 for _ in output.rglob('*'))} files, {sum(file.stat().st_size for file in output.rglob('*') if file.is_file()) >> 20} MB")

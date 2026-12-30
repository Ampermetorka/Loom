import os
from pathlib import Path
import plistlib
import re
import shutil
import sys
import xml.etree.ElementTree as ET

root = Path(__file__).resolve().parents[5]
out = Path(os.environ["LANE_DIR"])
host = out / "host"
sys.path.insert(0, str(root / "tools/farm"))
sys.path.insert(0, str(host / "packages/TelegramHost"))
from fwlib.build import NO_SANDBOX, heavy
from fwlib.slots import current
import mac

services = ["ImageDecodeService", "LottieRenderService", "MediaDecodeService", "AudioDecodeService"]


def build():
    project = host / "Telegram.xcodeproj"
    text = (project / "project.pbxproj").read_text()
    scheme = ET.Element("Scheme", version="1.7")
    action = ET.SubElement(scheme, "BuildAction", parallelizeBuildables="YES", buildImplicitDependencies="NO")
    entries = ET.SubElement(action, "BuildActionEntries")
    for name in services:
        target = re.search(r"([0-9A-F]{24}) /\* " + name + r" \*/ = \{\s+isa = PBXNativeTarget;", text)[1]
        entry = ET.SubElement(entries, "BuildActionEntry", buildForRunning="YES", buildForTesting="YES",
                              buildForProfiling="YES", buildForArchiving="YES", buildForAnalyzing="YES")
        ET.SubElement(entry, "BuildableReference", BuildableIdentifier="primary", BlueprintIdentifier=target,
                      BuildableName=name + ".xpc", BlueprintName=name, ReferencedContainer="container:Telegram.xcodeproj")
    ET.ElementTree(scheme).write(project / "xcshareddata/xcschemes/SampleServices.xcscheme")
    heavy(current(), ["xcodebuild", "-workspace", "Telegram-Mac.xcworkspace", "-scheme", "SampleServices",
                      "-configuration", "Debug", "-destination", "platform=macOS,arch=arm64",
                      "-derivedDataPath", out / "helpers", "-jobs", "3", "-skipPackagePluginValidation",
                      "-skipMacroValidation", "-disableAutomaticPackageResolution", *NO_SANDBOX,
                      "MACOSX_DEPLOYMENT_TARGET=12.0", "SWIFTC_DISABLE_SANDBOX=YES", "CODE_SIGNING_ALLOWED=NO",
                      "COMPILER_INDEX_STORE_ENABLE=NO", "build"], "services", cwd=host,
          extra={"LOOM_RUST_LIBRARY": str(host / "rust/app/build")})


def install():
    app, = (out / "tgbuild").rglob("Telegram gpui.app")
    contents = app / "Contents"
    identifier = plistlib.loads((contents / "Info.plist").read_bytes())["CFBundleIdentifier"]
    for name in services:
        src = out / "helpers/Build/Products/Debug" / (name + ".xpc")
        dst = contents / "XPCServices" / src.name
        if dst.is_dir():
            shutil.rmtree(dst)
        shutil.copytree(src, dst, symlinks=True)
        mac.own_service(host, dst, f"{identifier}.{name}")
    mac.run("codesign", "--force", "--sign", "-", app)


if __name__ == "__main__":
    build()
    install()

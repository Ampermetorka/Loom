import argparse
import io
import os
from pathlib import Path
import subprocess
import sys
import tarfile

parser = argparse.ArgumentParser(description="Build the original model reader with its six Swift fuzz seeds.")
parser.add_argument("out", type=Path)
parser.add_argument("--swift-tree", type=Path)
parser.add_argument("--target", help="Swift compiler target triple")
args = parser.parse_args()
out = args.out.resolve()
out.mkdir(exist_ok=True, parents=True)
tree = args.swift_tree
if tree is None:
    last_with_swift_reader = "3f9fa226e"
    tree = out / "swift"
    archive = subprocess.check_output(["git", "archive", last_with_swift_reader, "Sources/LoomFuzz", "Sources/Loom3D/Portable", "Sources/LoomPortableSIMD",
                                       "Sources/LoomSIMD", "Sources/LoomWireBytes", "Sources/LoomModelPayload"], cwd=Path(__file__).resolve().parents[2])
    tarfile.open(fileobj=io.BytesIO(archive)).extractall(tree, filter="data")
sources = tree.resolve() / "Sources"
fuzz = (sources / "LoomFuzz/Fuzz.swift").read_text(encoding="utf-8")
rng = fuzz[fuzz.index("public struct LoomFuzzRng"):fuzz.index("public enum LoomFuzz")]
corpus = fuzz[fuzz.index("    static let modelPayloadCorpus:"):fuzz.index("    public static func input(_ target:")]
demo = (sources / "Loom3D/Portable/DemoCharacter3D.swift").read_text(encoding="utf-8")
demo = demo[:demo.index("    public static func register(")].replace("import LoomModelPayload", "") + "}\n"
driver = demo + rng + "enum Reference {\n" + corpus + "}\n" + r"""
let arguments = CommandLine.arguments
if arguments.count == 4 {
    let seed = UInt64(arguments[1])!
    let start = Int(arguments[2])!
    for i in start..<(start + Int(arguments[3])!) {
        var rng = LoomFuzzRng(seed: seed, iteration: i)
        print(Reference.mutateModelPayload(&rng).base64EncodedString())
    }
} else if arguments.count == 2 {
    for data in Reference.modelPayloadCorpus { print(data.base64EncodedString()) }
} else {
    while let line = readLine() {
        let data = Data(base64Encoded: line)!
        for limits in [ModelPreviewLimits.untrusted, .plugin, .standard] {
            do {
                let payload = try ModelPreviewPayload.decode(data, limits: limits)
                print(payload.encoded().base64EncodedString())
            } catch {
                print("!" + String(describing: error))
            }
        }
    }
}
"""
(out / "main.swift").write_text(driver, encoding="utf-8")
compiler = [os.environ.get("SWIFTC", "swiftc"), "-O", "-j", "6", "-package-name", "Loom", "-module-cache-path", out / "modules", "-I", out]
if args.target:
    compiler.extend(["-target", args.target])
objects = []
modules = ["LoomWireBytes", "LoomSIMD"]
if sys.platform != "darwin":
    modules.insert(0, "LoomPortableSIMD")
for name in modules:
    obj = out / (name + (".obj" if os.name == "nt" else ".o"))
    files = [sources / name / "WireBytes.swift"] if name == "LoomWireBytes" else sorted((sources / name).glob("*.swift"))
    subprocess.run([*compiler, "-whole-module-optimization", "-parse-as-library", "-emit-object", "-emit-module",
                    "-module-name", name, "-emit-module-path", out / (name + ".swiftmodule"),
                    *files, "-o", obj], check=True, cwd=out)
    objects.append(obj)
program = out / ("swift-reference.exe" if os.name == "nt" else "swift-reference")
subprocess.run([*compiler, *sorted((sources / "LoomModelPayload").glob("*.swift")), out / "main.swift",
                *objects, "-o", program], check=True, cwd=out)

import base64
import itertools
from pathlib import Path
import re
import subprocess

root = Path(__file__).resolve().parents[2]
reference_base = "4def79d1f1058af0f3d139b44c582764a3a59552"


def reference_source(path):
    return subprocess.check_output(["git", "show", f"{reference_base}:{path}"], cwd=root).decode("utf-8")


def machine_limits(machine):
    chain = machine[machine.index("    private func chain"):machine.index("    func testAChain")]
    loop = machine[machine.index("        let x = LoomShaderExpr.convert", machine.index("func testAPointThatLeaves")):]
    loop = loop[:loop.index("        let m = try LoomShaderMachine")]
    return "enum Limits {\n" + chain.replace("private func", "private static func") + """
    static func programs() throws {
        func emit(_ program: LoomShaderProgram) throws {
            try program.validate()
            print((try? LoomShaderMachine(program)) == nil ? "refused" : "accepted", stored(program.value).base64EncodedString())
        }
        var branches = [40]
        while (try? LoomShaderMachine(chain(branches + [0]))) != nil { branches.append(0) }
        try emit(chain(Array(repeating: 40, count: 128)))
        try emit(chain(branches))
        try emit(chain(branches + [0]))
        let reserved = 32 + LoomShaderInput.allCases.filter { $0.available(in: .fill) }.reduce(0) { $0 + $1.type.components }
        let left = LoomShaderMachine.maxRegisters - reserved - 4
        let huge = LoomShaderType(.float, 4, columns: 4, count: 256)
        for extra in 0...1 {
            let rest = left % huge.components + extra
            var locals = Array(repeating: huge, count: left / huge.components)
            locals += Array(repeating: LoomShaderType.matrix(4), count: rest / 16)
            locals += Array(repeating: .float, count: rest % 16)
            let f = LoomShaderFunction(parameters: 0, locals: locals, returns: .float4, body: [])
            try emit(LoomShaderProgram(kind: .fill, globals: [], globalValues: [], functions: [f]))
        }
""" + loop + """
        try emit(LoomShaderProgram(kind: .fill, globals: [], globalValues: [], functions: [entry]))
    }
}
"""


def fixtures():
    language = reference_source("Tests/LoomTests/ShaderLanguageTests.swift")
    machine = reference_source("Tests/LoomTests/ShaderMachineTests.swift")
    random = reference_source("Tests/LoomTests/ShaderMachineRandomTests.swift")
    maker = random[random.index("private struct Dice"):random.index("final class ShaderMachineRandomTests")]
    language = language[:language.index("    #if os(macOS)")]
    language = re.sub(r"    static let packageRoot = .*", '    static let packageRoot = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)', language)
    language = language.replace("if let program = try? LoomShaderProgram(value: v) {",
                                'print("mutation", stored(v).base64EncodedString())\n            if let program = try? LoomShaderProgram(value: v) {')
    language = language.replace('let metal = program.metalSource(name: "edge")',
                                'captureEdge(program)\n        let metal = program.metalSource(name: "edge")')
    limits = machine_limits(machine)
    machine = machine[:machine.index("    private func chain")]
    desktop = reference_source("Devkit/desktop/Tests/LoomDesktopTests/DocumentShaderTests.swift")
    generator = desktop[desktop.index("    private struct Rng"):desktop.index("    private func picture")]
    generator = "enum Desktop {\n" + generator + """
    static func capturePrograms() throws {
        var writer = Writer(rng: Rng(state: 2728))
        for i in 0..<120 {
            let name = "random" + String(i)
            _ = try capture(writer.source(name), name: name)
        }
    }
}
"""
    code = limits + generator + maker + "\n" + language + "}\n" + machine + "}\n"
    code = code.replace("LoomShaderLanguage.compile(", "capture(")
    code = code.replace(": XCTestCase", "").replace("import XCTest", "")
    names = re.findall(r"func (test\w+)\(\) throws", machine)
    calls = ["Desktop.capturePrograms()", "l.testWGSLFixturesAreCurrent()", "l.testLoopsBecomeCountedLoops()",
             "l.testOpenLoopsKeepTheSmallestLimitTheirBoundGives()", "l.testImplicitConversionsBecomeExplicit()",
             "l.testDecoderRejectsMalformedProgramsWithoutCrashing()", "l.testSharedEmitterCoversAllTargetEdgeCases()"]
    calls += ["m." + n + "()" for n in names]
    return code + "\nfunc fixtures() throws {\nlet l = ShaderLanguageTests(), m = ShaderMachineTests()\ntry " + "\ntry ".join(calls) + "\n}\n"


def documents():
    pattern = r"LOOM_(?:FILL|MATERIAL|PLACE|INSTANCE|(?:COLOR|DISTORTION|LAYER)_EFFECT)\s*\(\s*(\w+)\s*\)\s*\{"
    files = subprocess.check_output(["git", "grep", "-l", "-E", r"LOOM_[A-Z_]+[[:space:]]*\(", "--",
                                     "*.loom", "*.md", "*Tests*.swift", "Sources/LoomFuzz/FuzzShader.swift"], cwd=root)
    for file in files.decode().splitlines():
        text = (root / file).read_text(encoding="utf-8").replace(r'\"', '"').replace(r"\n", "\n")
        if file.endswith("DocumentShaderTests.swift"):
            unpack = re.search(r'let unpack = "([^"]+)"', text)[1]
            glow = re.search(r'let glow = "([^"]+)"', text)[1]
            text = text.replace(r"\(unpack)", unpack)
            text = re.sub(r'\\\(glow\.replacingOccurrences\(of: "PLACE", with: "([^"]+)"\)\)',
                          lambda m: glow.replace("PLACE", m[1]), text)
        if file.endswith("ShaderCodeTests.swift"):
            for body in re.findall(r'let (?:numbers|subscripts|colors) = "([^"]+)"', text):
                yield file, "fill", "LOOM_FILL(fill) {\n" + body + "\n}"
        if file.endswith("LoomLayerHostTests.swift"):
            text = text.replace(r"\(name)", "test")
        for match in re.finditer(pattern, text):
            depth = 1
            for end in range(match.end(), len(text)):
                depth += (text[end] == "{") - (text[end] == "}")
                if not depth:
                    start = match.start()
                    source = text[start:end+1]
                    before = text[:start].rsplit('"""', 1)[-1].rsplit('"', 1)[-1].strip()
                    if before.startswith(("static ", "constant ", "float", "int ", "bool ", "uint ", "half")):
                        source = before + "\n" + source
                    if "\\(" not in source:
                        yield file, match[1], source
                    break


def sources(swift, items):
    lines = [name.encode() + b" " + base64.b64encode(source.encode()) for _, name, source in items]
    results = subprocess.check_output([swift, "sources"], input=b"\n".join(lines) + b"\n", cwd=root).splitlines()
    for item, result in zip(items, results, strict=True):
        yield item, base64.b64decode(result) if result != b"!" else None


def operations():
    one = ("abs sign floor ceil round trunc fract sqrt rsqrt exp exp2 log log2 sin cos tan asin acos atan "
           "sinh cosh tanh saturate radians degrees fwidth dfdx dfdy").split()
    two = "pow atan2 fmod mod min max step".split()
    three = "clamp mix smoothstep fma".split()
    expressions = [f"{name}(a)" for name in one] + [f"{name}(a,b)" for name in two]
    expressions += [f"{name}(a,b,b)" for name in three]
    expressions += ["length(x)", "normalize(x)", "distance(x,y)", "dot(x,y)", "cross(x,y)", "reflect(x,y)",
                    "refract(x,y,a)", "faceforward(x,y,x)", "determinant(m)", "transpose(m)[0]"]
    expressions += [f"a {op} b" for op in ["+", "-", "*", "/"]]
    expressions += [f"a {op} b ? a : b" for op in ["<", "<=", ">", ">=", "==", "!="]]
    for ty in ("int", "uint"):
        expressions += [f"float({ty}(a) {op} {ty}(b))" for op in ["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>"]]
        expressions += [f"float(~{ty}(a))", f"float(abs({ty}(a)))", f"float(clamp({ty}(a),{ty}(b),{ty}(1)))"]
    for expr in expressions:
        shape = expr.startswith(("normalize", "cross", "reflect", "refract", "faceforward", "transpose"))
        end = ", 1" if shape else ""
        yield "operations", "s", f"""LOOM_FILL(s) {{
            float a = position.x, b = position.y;
            float3 x = float3(a,b,1), y = float3(b,a,-1);
            float3x3 m = float3x3(x,y,float3(a,1,b));
            return half4({expr}{end});
        }}"""
    for i, j in itertools.permutations(range(3), 2):
        a, b = ["1"] * 3, ["2"] * 3
        a[i], b[j] = "position.x", "position.y"
        yield "cross", "s", ("LOOM_FILL(s) { return half4(cross(float3(" + ",".join(a)
                             + "),float3(" + ",".join(b) + ")),1); }")

    for size in range(2, 5):
        vector = f"float{size}"
        matrix = f"{vector}x{size}"
        x = ", ".join(["a", "b", "1", "-1"][:size])
        y = ", ".join(["b", "a", "-1", "1"][:size])
        cols = ", ".join(["x", "y", vector + "(1)", vector + "(-1)"][:size])
        for op in ["x+y", "x*y", "x-y", "x/y", "a*y", "x+b", "m*x", "y*m", "(m*m)[0]", "(m*b)[0]", "(a*m)[0]",
                   "determinant(m)", "distance(x,y)", "dot(x,y)", "normalize(x)", "faceforward(x,y,x)", "reflect(x,y)",
                   "refract(x,y,a)", "mix(x,y,y)", "smoothstep(x,y,y)", "fma(x,y,x)", "min(x,y)", "max(x,y)", "clamp(x,y,x)"]:
            scalar = op.startswith(("determinant", "distance", "dot"))
            pad = "" if scalar or size == 4 else ",1" if size == 3 else ",0,1"
            yield "matrix", "s", f"""LOOM_FILL(s) {{
                float a = position.x, b = position.y;
                {vector} x = {vector}({x}), y = {vector}({y});
                {matrix} m = {matrix}({cols});
                return half4({op}{pad});
            }}"""


def sprite_programs():
    source = reference_source("Tests/LoomTests/PlacedSpriteLayerTests.swift")
    spot = re.search(r"LOOM_PLACE\(spot\).*?\}", source, re.S)[0]
    paint = re.search(r'let paint = "([^"]+)"', source)[1]
    uv = re.search(r'let uv = "([^"]+)"', source)[1]
    return [("sprites", "spot", spot), ("sprites", "dot", paint), ("sprites", "dot", uv)]

import Foundation
import LoomCore

enum ShaderFill: String {
    case gradient, aurora, meshGradient, blob

    init?(_ shader: Value) {
        let spec = LoomShaderSpec(shader)
        guard spec.fill, spec.instances == .null else { return nil }
        self.init(rawValue: spec.name)
    }
}

extension Palette {
    func shaderColor(_ value: Value) -> SIMD4<Float> {
        let ink = ink(ColorRef(value), "clear")
        return SIMD4(Float(ink.r), Float(ink.g), Float(ink.b), Float(ink.a))
    }
}

struct ShaderArguments {
    static let unlimited = LoomShaderArguments.unlimited

    var values = [SIMD4<Float>](repeating: .zero, count: LoomShaderArguments.slotCount)

    init(_ list: [Value], _ palette: Palette, limit: Double = LoomShaderArguments.builtinLimit) {
        values = LoomShaderArguments.pack(list, limit: limit, color: palette.shaderColor)
    }
}

extension Painter {
    func passes(_ value: Value) -> [LoomShaderPass] {
        guard value != .null else { return [] }
        let list = LoomShaderPass.list(value, trusted: trusted) {
            LoomShaderArguments.packScalars($0, limit: ShaderArguments.unlimited, color: palette.shaderColor)
        }
        return (list ?? []).filter { pass in
            guard let name = pass.name else { return true }
            return portableFills.shaders[name].map { $0.isEffect || $0.kind == .fill } ?? false
        }
    }
}

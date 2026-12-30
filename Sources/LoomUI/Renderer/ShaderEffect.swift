import Foundation
import LoomCore

enum ShaderEffect: String {
    case grayscale, tint, shimmer, noise, wave, ripple, pixellate, mosaic, glow, identity, scatter, document

    init?(_ e: Element) {
        let spec = LoomShaderSpec(e.style.shader)
        guard Self.covers(e), !spec.fill, spec.instances == .null, !spec.name.isEmpty, let passes = Self.passes(of: spec.passes),
              spec.name != "identity" || !passes.isEmpty else { return nil }
        self = Self(rawValue: spec.name) ?? .document
    }

    static func passes(of value: Value) -> [LoomShaderPass]? {
        value == .null ? [] : LoomShaderPass.list(value, trusted: false) { _ in [] }
    }

    static func covers(_ e: Element) -> Bool {
        switch e.kind {
        case .scroll, .hscroll, .textField, .searchField, .tokenField, .media: return false
        default: return true
        }
    }
}

extension LoomShaderPass {
    var blurFlags: UInt32 { (extendsEdges ? 1 : 0) | (linearLight ? 2 : 0) | (within == nil ? 0 : 4) }
}

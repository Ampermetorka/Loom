import Foundation
import LoomCore

enum GlassProgramShader: UInt32, CaseIterable, Sendable {
    case body = 1, overlay = 2, controls = 3, pyramid8 = 4, pyramid16 = 5, sdf = 6, opacity = 7, flood = 8
}

enum GlassProgramFormat: UInt32, Sendable {
    case rgba8Unorm = 0, rgba16Float = 1, r32Float = 2, r8Unorm = 3
}

struct GlassProgramTexture: Equatable, Sendable {
    var width: Int
    var height: Int
    var format: GlassProgramFormat
    var mips: Int = 1
}

enum GlassProgramBinding: Equatable, Sendable {
    case frame
    case texture(Int)
    case textureMip(Int, mip: Int)
    case image(Int)
    case linearSampler
    case uniform([Float])
    case storage([Float])
    case target
}

enum GlassProgramBlend: UInt32, Sendable {
    case replace = 0, sourceOver = 1
}

enum GlassProgramAction: Equatable, Sendable {
    case compute(x: Int, y: Int)
    case draw(blend: GlassProgramBlend, first: Int, count: Int, area: [Float]?)
}

struct GlassProgramStep: Equatable, Sendable {
    var shader: GlassProgramShader
    var entry: GlassProgramEntry
    var target: GlassProgramTarget
    var action: GlassProgramAction
    var bindings: [GlassProgramBinding]
}

struct GlassProgramImage: Equatable, Sendable {
    enum Content: Equatable, Sendable {
        case pixels([UInt8])
        case steps(textures: [GlassProgramTexture], steps: [GlassProgramStep])
    }

    var id: UInt64
    var texture: GlassProgramTexture
    var content: Content
}

struct GlassProgram: Equatable, Sendable {
    static let magic: UInt32 = 0x4c47_4c31

    var bounds: [Float]
    var textures: [GlassProgramTexture]
    var images: [GlassProgramImage]
    var steps: [GlassProgramStep]
    var bytes: [UInt8] = []
}

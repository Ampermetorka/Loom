import CLoomHost
import Foundation
import LoomCore
@_spi(LoomDesktop) import LoomUI

final class PortableFills {
    static let movingSide = 1024.0
    static let stillSide = 1024.0
    private static let movingWork = 2e6
    private static let stillWork = 2e7
    private static let leastWork = movingWork / 32
    private static let chainWork = 4e6
    private static let sharpeningWork = 6e6
    private static let mostChainWork = 6e8
    private static let runs = 0.1
    private static let settles = 2.0
    static let keptTurns = 300
    private static let mostKeptBytes = 32 << 20

    private struct Key: Equatable {
        let width: Int
        let height: Int
        let size: CGSize
        let arguments: [SIMD4<Float>]
        let time: Float
        var name = ""
        var inputs: [BoundInput] = []
        var passes: [LoomShaderPass] = []
    }

    private final class Shown {
        var key: Key?
        var bgra: [UInt8] = []
        var width = 0
        var chain: ShaderChain?
        var changed = -Double.infinity
        var sharpens = 0.0
        var isKept: Bool { key?.passes.isEmpty == false }
        var turn = 0
    }

    private let fills: Set<String>
    private var shown: [ObjectIdentifier: Shown] = [:]
    private var spent = 0.0
    private var movers = 0
    private var lastMovers = 0
    private var sharpened = PortableFills.sharpeningWork
    var drawsOneFrame = false
    private(set) var computed = 0
    let shaders: DocumentShaders
    let textures = ShaderTextures()

    init(_ document: Document) {
        shaders = DocumentShaders(document)
        fills = Set(shaders.infos.compactMap { LoomShaderCode.program($0.value)?.kind == .fill ? $0.key : nil })
    }

    func draws(_ name: String) -> Bool { fills.contains(name) }

    private func hold(_ e: Element, turn: Int) -> Shown {
        let id = ObjectIdentifier(e), held = shown[id] ?? Shown()
        shown[id] = held
        held.turn = turn
        return held
    }

    func picture(_ name: String, for e: Element, size: CGSize, magnitude: Double, arguments: ShaderArguments, inputs: [BoundInput] = [], time: Float, moving: Bool, turn: Int) -> (bgra: [UInt8], width: Int)? {
        guard let shader = shaders[name], shader.kind == .fill, size.width > 0, size.height > 0 else { return nil }
        let work = moving ? max(Self.movingWork - spent, Self.leastWork) : Self.stillWork
        let (width, height) = Self.sides(size, magnitude, moving, cost: shader.cost, work: work)
        let held = hold(e, turn: turn)
        held.chain = nil
        let key = Key(width: width, height: height, size: size, arguments: arguments.values, time: time, inputs: inputs)
        if held.key == key { return (held.bgra, width) }
        guard let made = shader.picture(width: width, height: height, size: size, arguments: arguments.values, time: time, inputs: inputs) else { return nil }
        if moving { spent += shader.cost * Double(width * height) }
        held.key = key
        held.bgra = made.bgra
        computed += 1
        return (made.bgra, width)
    }

    private static func sides(_ size: CGSize, _ magnitude: Double, _ moving: Bool, cost: Double = 0, work: Double = .infinity) -> (Int, Int) {
        let wanted = max(Double(size.width), Double(size.height)) * magnitude, area = Double(size.width) * Double(size.height) * magnitude * magnitude
        let cap = moving ? movingSide : stillSide
        let fit = min(1, cap / max(1, wanted), (work / max(1, cost * area)).squareRoot())
        func side(_ length: CGFloat) -> Int { max(1, Int((Double(length) * magnitude * fit).rounded())) }
        return (side(size.width), side(size.height))
    }

    func chain(_ name: String, _ passes: [LoomShaderPass], for e: Element, size: CGSize, magnitude: Double, arguments: ShaderArguments, inputs: [BoundInput] = [], time: Float, moving: Bool,
               loading: Bool = false, now: Double = 0, turn: Int) -> (bgra: [UInt8], width: Int, wait: Double?)? {
        guard let shader = shaders[name], shader.kind == .fill, size.width > 0, size.height > 0 else { return nil }
        let steps = [ShaderStep(shader: shader, arguments: arguments.values)] + passes.map { ShaderStep($0, shaders) }
        let cost = steps.reduce(0) { $0 + $1.cost }
        func sides(_ work: Double) -> (Int, Int) { Self.sides(size, magnitude, moving, cost: cost, work: work) }
        func chain(_ sides: (Int, Int)) -> ShaderChain { ShaderChain(steps: steps, width: sides.0, height: sides.1, size: size, time: time, inputs: inputs) }
        func share() -> Double {
            movers += 1
            return min(Self.movingWork, Self.chainWork / Double(max(movers, lastMovers)))
        }
        let whole = sides(moving ? share() : Self.mostChainWork), held = hold(e, turn: turn)
        let key = Key(width: whole.0, height: whole.1, size: size, arguments: arguments.values, time: time, name: name, inputs: inputs, passes: passes)
        if held.key != key {
            let since = moving ? .infinity : now - held.changed
            let quick = moving || drawsOneFrame ? whole : sides(since < Self.runs ? share() : since < Self.settles ? Self.stillWork : Self.sharpeningWork)
            var work = Double.infinity
            guard let made = chain(quick).advance(&work) else { return nil }
            held.key = key
            held.bgra = made.bgra
            held.width = made.width
            held.chain = quick == whole ? nil : chain(whole)
            if !moving, !loading { held.changed = now }
            held.sharpens = since < Self.runs ? now + 2 * Self.runs : since < Self.settles ? now + Self.settles : now
            computed += 1
        } else if let chain = held.chain, sharpened > 0, now >= held.sharpens {
            if let made = chain.advance(&sharpened) {
                held.bgra = made.bgra
                held.width = made.width
                held.chain = nil
            } else if chain.failed {
                held.chain = nil
            }
        }
        return (held.bgra, held.width, held.chain == nil ? nil : max(1.0 / 60, held.sharpens - now))
    }

    private func forget(before turn: Int) {
        shown = shown.filter { $0.value.turn >= turn || $0.value.isKept && turn - $0.value.turn <= Self.keptTurns }
        var bytes = 0
        for (id, held) in shown.filter({ $0.value.turn < turn }).sorted(by: { $0.value.turn > $1.value.turn }) {
            bytes += held.bgra.count
            if bytes > Self.mostKeptBytes { shown[id] = nil }
        }
    }

    @discardableResult
    func finish(turn: Int) -> Bool {
        spent = 0
        (movers, lastMovers) = (0, movers)
        sharpened = Self.sharpeningWork
        if shown.values.contains(where: { $0.turn < turn }) { forget(before: turn) }
        return textures.finish(turn: turn)
    }
}

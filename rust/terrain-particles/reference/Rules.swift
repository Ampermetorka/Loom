import Foundation
@testable import LoomCore

private func words(_ bits: UInt64) -> [UInt32] {
    [UInt32(truncatingIfNeeded: bits), UInt32(truncatingIfNeeded: bits >> 32)]
}

private func doubles(_ writer: inout CompareWriter, _ name: String, _ values: some Sequence<Double>) throws {
    try writer.words(name, values.flatMap { words($0.bitPattern) })
}

private func evenTimes(_ count: Int) -> [Double] { (0 ..< count).map { count == 1 ? 0 : Double($0) / Double(count - 1) } }

private func normalizedTimes(_ given: [Double]) -> [Double] {
    var latest = 0.0
    return given.map { value in
        if value.isFinite { latest = max(latest, min(value, 1)) }
        return latest
    }
}

private func writeTimes(_ writer: inout CompareWriter, _ name: String, _ times: [Double], _ queries: [Double]) throws {
    try doubles(&writer, "\(name).even", evenTimes(times.count))
    let normalized = normalizedTimes(times)
    try doubles(&writer, "\(name).normalized", normalized)
    for (mode, input) in [("raw", times), ("normalized", normalized)] {
        let floatTimes = input.map { Float($0) }
        for (index, progress) in queries.enumerated() {
            let double = LoomParticles.sampleSegment(count: input.count, at: progress) { input[$0] }
            try writer.words("\(name).\(mode).double.\(index)", double.map {
                [UInt32($0.from), UInt32($0.to)] + words($0.fraction.bitPattern)
            } ?? [])
            let float = LoomParticles.sampleSegment(count: floatTimes.count, at: Float(progress)) { floatTimes[$0] }
            try writer.words("\(name).\(mode).float.\(index)", float.map {
                [UInt32($0.from), UInt32($0.to), $0.fraction.bitPattern]
            } ?? [])
        }
    }
}

private func rgba(_ ref: ColorRef?) -> (red: Double, green: Double, blue: Double, alpha: Double) {
    guard case let .rgba(packed)? = ref else { return (0, 0, 0, 0) }
    return (Double(packed >> 24 & 255) / 255, Double(packed >> 16 & 255) / 255,
            Double(packed >> 8 & 255) / 255, Double(packed & 255) / 255)
}

private func writeFrames(_ writer: inout CompareWriter, _ name: String, _ packed: [UInt32],
                         _ times: [Double]?, _ lifetime: Double) throws {
    var config: [String: Value] = ["colors": .list(packed.map { .string(String(format: "#%08x", $0)) })]
    if let times { config["times"] = .list(times.map { .double($0) }) }
    let frames = LoomParticles.keyframes(.record(config), color: rgba)
    try writer.word("\(name).valid", frames.isEmpty ? 0 : 1)
    func values(_ frame: LoomParticleColorKeyframe) -> [Double] {
        [frame.time, frame.red, frame.green, frame.blue, frame.alpha]
    }
    try doubles(&writer, "\(name).frames", frames.flatMap(values))
    let fade = LoomParticles.fade(frames, lifetime: lifetime)
    try doubles(&writer, "\(name).start", fade.map { values($0.start) } ?? [])
    try doubles(&writer, "\(name).speed", fade?.speed.map(values) ?? [])
}

private func cell(_ birthRate: Double, _ lifetime: Double, _ lifetimeRange: Double) -> Value {
    ["birthRate": .double(birthRate), "lifetime": .double(lifetime), "lifetimeRange": .double(lifetimeRange)]
}

private func writeCells(_ writer: inout CompareWriter, _ name: String, _ rawCells: [Value],
                        _ maxLife: Double, _ cellLimit: Int, _ burst: Double?) throws {
    let cells = rawCells.map { LoomParticleCell($0, image: "") }
    func span(_ cell: LoomParticleCell) -> Double { cell.lifetime + cell.lifetimeRange }
    try doubles(&writer, "\(name).double", [LoomParticles.rateScale(cells, limit: 81.25, span: span)])
    try writer.floats("\(name).float", [LoomParticles.rateScale(live: cells.reduce(Float.zero) { $0 + Float($1.birthRate) * max(Float(span($1)), 0.01) }, limit: 81.25)])
    func values(_ cell: LoomParticleCell) -> [Double] { [cell.birthRate, cell.lifetime, cell.lifetimeRange] }
    let bounded = cells.map { cell in
        var cell = cell
        let life = min(max(Float(cell.lifetime), 0), Float(maxLife))
        cell.lifetime = Double(life)
        cell.lifetimeRange = Double(min(max(Float(cell.lifetimeRange), 0), Float(maxLife) - life))
        return cell
    }
    try doubles(&writer, "\(name).bounded", bounded.flatMap(values))
    let configured = LoomParticles.configuredCells(["cells": .list(rawCells)], image: "", maxDuration: 12.5,
                                                   maxParticles: 81.25, cellLimit: rawCells.isEmpty ? 0 : cellLimit,
                                                   maxLife: maxLife, burst: burst, span: span)
    try doubles(&writer, "\(name).configured", configured.flatMap(values))
}

func writeRules(_ writer: inout CompareWriter, _ rng: inout CompareRNG) throws {
    for (index, id) in ["", "particle", "\0line\n", "Круг🐈", "é", "e\u{301}"].enumerated() {
        try writer.words("seed.\(index)", words(id.utf8.reduce(0xcbf2_9ce4_8422_2325) { ($0 ^ UInt64($1)) &* 0x0000_0100_0000_01b3 }))
    }
    let edge: [Double] = [
        -.infinity, -.greatestFiniteMagnitude, -1.0, -0.0, 0.0, .leastNonzeroMagnitude,
        0.01, 0.02, 0.25, 1.0, .greatestFiniteMagnitude, .infinity, .nan,
    ]
    for (index, value) in edge.enumerated() {
        let name = "scalar.\(index)"
        let raw: Value = .double(value)
        try doubles(&writer, "\(name).coordinate", raw.asCoordinate.map { [Double($0)] } ?? [])
        try doubles(&writer, "\(name).duration", LoomParticles.duration(["duration": raw]).map { [$0] } ?? [])
        try doubles(&writer, "\(name).radians", [LoomParticleCell(["direction": raw], image: "").direction])
        let limits: [Double] = [-.infinity, -0.0, 0.01, 0.5, 2.0, .infinity, .nan]
        for (index, limit) in limits.enumerated() {
            let burst = LoomParticles.duration(["duration": raw]).map { max(LoomParticles.minimumBurstDuration, min($0, limit)) }
            try doubles(&writer, "\(name).burst.\(index)", burst.map { [$0] } ?? [])
            if limit != -.infinity || value.isFinite && Float(value).isFinite {
                try doubles(&writer, "\(name).rate.double.\(index)", [LoomParticles.rateScale(live: value, limit: limit)])
                try writer.floats("\(name).rate.float.\(index)", [LoomParticles.rateScale(live: Float(value), limit: Float(limit))])
            }
        }
    }
    let queries = [-0.5, -0.0, 0.25, 0.5, 0.625, 1.0, 2.0, Double.nan]
    let edgeTimes: [[Double]] = [
        [], [0.0], [-0.0, 0.25, 0.25, 1.0], [.nan, -.infinity, 0.25, .infinity, 0.5],
        [0.5, -0.25, 0.25, 1.25],
    ]
    for (index, times) in edgeTimes.enumerated() {
        try writeTimes(&writer, "times.edge.\(index)", times, queries)
    }
    let colors: [UInt32] = [0x0022_cc00, 0xff00_0080, 0x4455_6600, 0x0000_ff80, 0xaa00_0000]
    let times: [Double] = [0.0, 0.25, .nan, 0.75, .infinity]
    let edgeFrames: [([UInt32], [Double]?, Double)] = [
        ([], nil, 2.0),
        (Array(colors.prefix(1)), nil, 2.0),
        (colors, times, 2.123_456_789),
        (colors, Array(times.prefix(1)), 0.001),
        (Array(colors.dropFirst().prefix(3)), [0.5, 0.5, 0.5], 2.0),
        (Array(repeating: 0x3322_0000, count: 64), nil, 2.0),
        (Array(repeating: 0x3322_0000, count: 65), nil, 2.0),
    ]
    for (index, (colors, times, life)) in edgeFrames.enumerated() {
        try writeFrames(&writer, "keyframes.edge.\(index)", colors, times, life)
    }
    let cells = [cell(0.0, 0.0, -0.0), cell(500.0, 14.0, 1.25), cell(-2.0, -10.0, 3.5), cell(1.0, -0.0, -2.5)]
    try writeCells(&writer, "cells.edge.0", [], 2.0, 0, nil)
    try writeCells(&writer, "cells.edge.1", cells, 2.123_455_566, 10, 0.0)
    let size = CGSize(width: 200.0, height: 100.0)
    let area = LoomParticles.area(["x": .double(-.infinity), "y": .double(.nan), "width": .double(.infinity)], in: size)
    try doubles(&writer, "area.edge", [area.center.x, area.center.y, area.size.width, area.size.height].map { Double($0) })

    for index in 0..<96 {
        let count = Int(rng.nextUInt32() % 17)
        let times = (0..<count).map { _ in Double(rng.unitFloat()) * 1.5 - 0.25 }
        let query = Double(rng.unitFloat())
        try writeTimes(&writer, "times.random.\(index)", times, [query])
        let colors = (0..<count).map { _ in
            let packed = rng.nextUInt32()
            return packed & 0x100 == 0 ? packed & ~0xff : packed
        }
        let lifetime = Double(rng.unitFloat()) * 3.0
        try writeFrames(&writer, "keyframes.random.\(index)", colors, times, lifetime)
        let cells = (0..<count).map { _ in
            let rate = Double(rng.unitFloat()) * 250.0 - 20.0
            let life = Double(rng.unitFloat()) * 18.0 - 2.0
            let range = Double(rng.unitFloat()) * 9.0 - 1.0
            return cell(rate, life, range)
        }
        let burst = index % 2 == 0 ? query : nil
        try writeCells(&writer, "cells.random.\(index)", cells, lifetime, count / 2 + 1, burst)
        let name = "area.random.\(index)"
        let area = LoomParticles.area(["x": .double(query), "y": .double(lifetime), "height": .double(-0.0)], in: size)
        try doubles(&writer, name, [area.center.x, area.center.y, area.size.width, area.size.height].map { Double($0) })
        let angle = CGFloat(query * 3.0), radius = area.size.width / 2 * CGFloat(lifetime)
        try doubles(&writer, "\(name).circle", [Double(area.center.x + cos(angle) * radius), Double(area.center.y + sin(angle) * radius)])
    }
}

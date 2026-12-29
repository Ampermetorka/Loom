import LoomGeometry
import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class SVGFilterTests: XCTestCase {
    private func compile(_ body: String, limits: VectorLimits = .app, warnings expected: [String] = []) throws -> VectorContent {
        let (vector, warnings) = try LoomSVG.compile("<svg viewBox='0 0 100 100'>\(body)</svg>", limits: limits)
        XCTAssertEqual(warnings, expected, body)
        XCTAssertEqual(try LoomVector.decode(vector.encoded(), limits: limits), vector)
        XCTAssertNil(vector.content.validate(limits))
        return vector.content
    }

    private func effect(_ steps: String, filter: String = "color-interpolation-filters='sRGB'", warnings: [String] = []) throws -> VectorEffect? {
        try compile("<filter id='f' filterUnits='userSpaceOnUse' x='-50' y='-50' width='200' height='200' \(filter)>\(steps)</filter><rect width='40' height='40' fill='red' filter='url(#f)'/>", warnings: warnings).effects.first
    }

    private let start = "<feFlood flood-opacity='0' result='back'/>"
    private let solid = "<feColorMatrix in='SourceAlpha' type='matrix' values='0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 127 0' result='hard'/>"
    private func dyed(_ alpha: String) -> String { "<feColorMatrix type='matrix' values='0 0 0 0 1 0 0 0 0 0 0 0 0 0 0 0 0 0 \(alpha) 0'/>" }

    func testFigmaEffects() throws {
        let blur = try XCTUnwrap(effect("\(start)<feBlend in='SourceGraphic' in2='back' result='shape'/><feGaussianBlur stdDeviation='2.5'/>"))
        XCTAssertEqual([blur.blur, Float(blur.shadows.count)], [2.5, 0])
        let drop = "\(start)\(solid)<feOffset dx='1' dy='-4'/><feGaussianBlur stdDeviation='2'/><feComposite in2='hard' operator='out'/>\(dyed("0.4"))<feBlend mode='normal' in2='back' result='drop'/>"
        let inner = "\(solid)<feOffset dy='3'/><feGaussianBlur stdDeviation='1.5'/><feComposite in2='hard' operator='arithmetic' k2='-1' k3='1'/>\(dyed("1"))<feBlend mode='normal' in2='shape' result='inner'/>"
        let all = try XCTUnwrap(effect("\(drop)<feBlend in='SourceGraphic' in2='drop' result='shape'/>\(inner)<feGaussianBlur stdDeviation='1'/>"))
        XCTAssertEqual(all.shadows, [shadow(1, -4, 2, 0xff00_0066, solid: true, cutOut: true), shadow(0, 3, 1.5, 0xff00_00ff, inner: true, solid: true)])
        XCTAssertEqual(all.blur, 1)
        XCTAssertTrue(all.drawsSource)
        XCTAssertFalse(all.isLinear)
    }

    func testChainsOfOtherPrograms() throws {
        let merge = "<feMerge><feMergeNode/><feMergeNode in='SourceGraphic'/></feMerge>"
        XCTAssertEqual(try effect("<feOffset in='SourceAlpha' dy='2' result='o'/><feGaussianBlur in='o' stdDeviation='3 3' result='b'/>\(dyed("0.5"))\(merge)")?.shadows, [shadow(0, 2, 3, 0xff00_0080)])
        XCTAssertEqual(try effect("<feFlood flood-color='lime' flood-opacity='.2' result='flood'/><feComposite in='flood' in2='SourceGraphic' operator='in'/><feGaussianBlur stdDeviation='4'/><feOffset dx='5' result='o'/><feComposite in='SourceGraphic' in2='o'/>")?.shadows, [shadow(5, 0, 4, 0x00ff_0033)])
        XCTAssertEqual(try effect("<feDropShadow dx='1' flood-color='blue'/>")?.shadows, [shadow(1, 2, 2, 0x0000_ffff)])
        let alone = try XCTUnwrap(effect("<feOffset in='SourceAlpha' dy='2'/><feGaussianBlur stdDeviation='1'/>"))
        XCTAssertFalse(alone.drawsSource)
        XCTAssertEqual(try effect("<feGaussianBlur stdDeviation='1'/>", filter: "")?.isLinear, true)
        XCTAssertEqual(try effect("<feOffset in='SourceAlpha' dy='2'/><feGaussianBlur stdDeviation='1'/><feColorMatrix values='0 0 0 0 .5 0 0 0 0 0 0 0 0 0 0 0 0 0 1 0'/>\(merge)", filter: "")?.shadows.first?.color, 0xbc00_00ff)
    }

    func testFilterFunctions() throws {
        let c = try compile("<rect width='9' height='9' style='filter:blur(2px) drop-shadow(1px 2px 3px rgba(255, 0, 0, .5)) drop-shadow(blue 4px 5px)'/>")
        XCTAssertEqual(c.effects.map(\.blur), [2, 0, 0])
        XCTAssertEqual(c.effects.flatMap(\.shadows), [shadow(1, 2, 3, 0xff00_0080), shadow(4, 5, 0, 0x0000_ffff)])
        XCTAssertEqual(c.nodes.prefix(4).map(\.effect), [-1, 2, 1, 0])
        XCTAssertEqual(try compile("<rect width='9' height='9' filter='none'/>").nodes.count, 1)
        var layered = c
        layered.effects[1].shadows = Array(repeating: shadow(1, 2, 3, 0xff00_0080), count: 8)
        XCTAssertEqual(try LoomVector.decode(LoomVector(layered).encoded()).content, layered)
    }

    func testAnOlderReaderDrawsWithoutTheEffects() throws {
        let c = try compile("<path d='M0 0h9' stroke='red' stroke-dasharray='3 2'/><rect width='9' height='9' filter='drop-shadow(-3px 2px 1px #12345678)'/>")
        var old = c
        old.dashes += VectorEffect.pack(c.effects, c.nodes)
        old.effects = []
        for index in old.nodes.indices { old.nodes[index].effect = -1 }
        XCTAssertNil(old.validate(.app))
        XCTAssertEqual(LoomVector(old).encoded(), LoomVector(c).encoded())
        for broken in [old.dashes.count - 1, old.dashes.count - 3, old.dashes.count - 4, 2] {
            var damaged = old
            damaged.dashes[broken] = 77
            let read = try LoomVector.decode(LoomVector(damaged).encoded()).content
            XCTAssertTrue(read.effects.isEmpty || read.validate(.app) == nil)
        }
        XCTAssertEqual(LoomVector(try compile("<rect width='9' height='9'/>")).encoded().count, 92)
    }
}

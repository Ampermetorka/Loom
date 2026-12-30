@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class RingTests: XCTestCase {
    private let ring = "M30 1A29 29 0 1 1 30 59A29 29 0 1 1 30 1Z", arcs = "M32 1A29 29 0 0 1 58 38M56 43A29 29 0 0 1 4 43"

    func testOnlyPlainOutlinesTurnWithoutAPicture() throws {
        let line = "Path(\"\(ring)\").border(\"#3DA1FD\", 2).frame(width: 60, height: 60)"
        func turns(_ view: String) throws -> Bool {
            let stage = try PaintStage("ZStack { \(view) }.frame(width: 90, height: 80)")
            _ = stage.frame(0)
            let view = stage.session.layout(in: stage.size).children[0]
            return stage.painter.turnsExactly(view, stage.painter.look(view), nil)
        }
        for view in [line, "ZStack { \(line) }", "ZStack { ZStack { \(line)\n\(line).rotation(30) }\n\(line) }.replicate(count: 3, rotation: 30)", "ZStack { \(line)\nText(\"A\").hidden(true) }"] {
            XCTAssertTrue(try turns(view), view)
        }
        for change in [".shadow(radius: 4)", ".blur(2)", ".blend(\"multiply\")", ".mask(\"circle\")", ".backdrop(\"blur\")"] {
            XCTAssertFalse(try turns(line + change), change)
            XCTAssertFalse(try turns("ZStack { \(line) }" + change), change)
            XCTAssertFalse(try turns("ZStack { \(line + change) }"), change)
        }
        for view in ["Text(\"A\")", "ZStack { \(line)\nText(\"A\") }", "ZStack { \(line) }.background(\"card\")", "ZStack { \(line) }.clip()", "ZStack { \(line) }.hoverColor(\"card\")", "Rect().fill(\"card\").frame(width: 20, height: 20)"] {
            XCTAssertFalse(try turns(view), view)
        }
    }
}

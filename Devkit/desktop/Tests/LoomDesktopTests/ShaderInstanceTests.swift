@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class ShaderInstanceTests: XCTestCase {
    private let blank = ##"Rect().frame(width: 96, height: 96).fill("#FFFFFF")"##

    private func shot(_ body: String, state: [String: Value] = [:], changes: [LoomTrust] = []) throws -> Data {
        let screen = try Screen(document: LoomCompiler.compile(body), title: "", size: CGSize(width: 96, height: 96), state: state)
        let pause = Desktop.pause, ahead = Desktop.ahead
        defer { Desktop.pause = pause; Desktop.ahead = ahead }
        var pending = changes.makeIterator()
        Desktop.pause = { _ in
            if let trust = pending.next() { screen.runtime.trust = trust }
        }
        let picture = try pictureData(screen, ["--scale", "1"] + changes.flatMap { _ in ["--wait", "0"] })
        XCTAssertNil(pending.next())
        return picture
    }

    func testAnUnchangedBatchIsAdmittedAgainWhenTrustChanges() throws {
        let bar: Value = ["x": 48, "y": 40, "width": 16, "height": 64]
        let state: [String: Value] = ["bars": .list(Array(repeating: bar, count: 513))]
        let empty = try shot(blank)
        for body in [
            #"MetalView("quad", "red", instances: bars)"#,
            #"MetalView("atlas", "red", instances: [["glyph": "$", "x": 32, "y": 64]], textures: [["glyphs": "$", "size": 34]])"#,
        ] {
            let source = "state bars = []\n" + body + ##".frame(width: 96, height: 96).background("#FFFFFF")"##
            let painted = try shot(source, state: state)
            XCTAssertNotEqual(painted, empty)
            XCTAssertEqual(try shot(source, state: state, changes: [.untrusted]), empty)
            XCTAssertEqual(try shot(source, state: state, changes: [.untrusted, .app]), painted)
        }
    }
}

import LoomCompiler
import XCTest
@testable import LoomCore

final class RealizedRowTests: XCTestCase {
    private final class Screen {
        let session: LoomLayoutSession
        private(set) var realized: [Element] = []

        init() throws {
            let document = try LoomCompiler.compile("""
            ScrollView { List(spacing: 0) { for row in range(60) key row { Rect().frame(height: 20) } } }.frame(width: 100, height: 100)
            """)
            session = LoomLayoutSession(document: document, measurer: FixedMeasurer(), visibleRowsOnly: true)
            session.flushed = { [unowned self] result, _ in
                realized += result.realizedRows
            }
        }

        var list: Element { get throws { try XCTUnwrap(session.runtime.lazyForEaches.first) } }

        func show(at offset: CGFloat? = nil) throws {
            realized = []
            if let offset { try XCTUnwrap(list.verticalListPlace?.scroll).scrollOffset.y = offset }
            _ = session.layout(in: CGSize(width: 100, height: 100))
        }
    }

    func testAnUpdateNamesEachRowThatItBuildsOnce() throws {
        let screen = try Screen()
        try screen.show()
        XCTAssertEqual(screen.realized.map(ObjectIdentifier.init), try screen.list.children.map(ObjectIdentifier.init))
        try screen.show()
        XCTAssertTrue(screen.realized.isEmpty)
        let old = Set(try screen.list.children.map(\.key))
        try screen.show(at: 100)
        XCTAssertFalse(screen.realized.isEmpty)
        XCTAssertEqual(Set(screen.realized.map(\.key)), Set(try screen.list.children.map(\.key)).subtracting(old))
        XCTAssertEqual(Set(screen.realized.map(\.key)).count, screen.realized.count)
        try screen.show(at: 900)
        XCTAssertEqual(Set(screen.realized.map(ObjectIdentifier.init)), Set(try screen.list.children.map(ObjectIdentifier.init)))
    }
}

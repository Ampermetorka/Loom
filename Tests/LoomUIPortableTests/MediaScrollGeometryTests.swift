import LoomCompiler
import LoomCore
@testable import LoomUI
import XCTest

final class MediaScrollGeometryTests: XCTestCase {
    func testHostedViewUsesNearestVerticalScrollOnly() throws {
        let runtime = LoomTestPage(document: try LoomCompiler.compile("ScrollView { ScrollView { Rect() } }"))
        let inner = try XCTUnwrap(runtime.root.children.first)
        let child = try XCTUnwrap(inner.children.first)
        let vertical = LoomMediaScrollPolicy.container(for: child, mediaFollowsScroll: false, hostedViewsFollowScroll: true) { _ in (1, false, true) }
        XCTAssertTrue(vertical?.0 === inner)
        XCTAssertNil(LoomMediaScrollPolicy.container(for: child, mediaFollowsScroll: true, hostedViewsFollowScroll: true) { (1, $0 === inner, true) })
        XCTAssertNil(LoomMediaScrollPolicy.container(for: child, mediaFollowsScroll: true, hostedViewsFollowScroll: false) { _ in (1, false, true) })
    }
}

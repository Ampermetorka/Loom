#if LOOM_PORTABLE
import Foundation
import LoomCompiler
import LoomCore
@testable import LoomNavigation
@testable import LoomUI
import XCTest

final class PortableFollowMotionTests: HeldMotionTestCase {
    private let window = LoomViewWindow(size: CGSize(width: 300, height: 300))
    private let field = LoomHostView(frame: .zero)

    override func tearDown() {
        for view in window.root.subviews { view.removeFromSuperview() }
        super.tearDown()
    }

    func testAReleasedViewStopsAtOnce() throws {
        let source = """
        ZStack(alignment: .topLeading) { Media("field").frame(width: 80, height: 40).id("field") }
            .frame(width: 200, height: 100).keyframes(y: [-50, 0], opacity: [0, 1], duration: 1, curve: "linear")
        """
        let view = LoomView(document: try LoomCompiler.compile(source), frame: window.root.bounds, trust: .app)
        view.media = { [field] _, _ in LoomHostedControl(field, opacity: true, motion: true) }
        window.root.addSubview(view)
        view.updateNow()
        let element = try XCTUnwrap(view.element(id: "field"))
        XCTAssertTrue(view.releaseNative(for: element) === field)
        XCTAssertEqual(field.shownFrame, field.frame)
        XCTAssertEqual(field.shownOpacity, 1)
    }
}
#endif

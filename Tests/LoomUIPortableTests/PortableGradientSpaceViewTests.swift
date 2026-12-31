#if LOOM_PORTABLE
import Foundation
import LoomCompiler
import LoomCore
@testable import LoomNavigation
@testable import LoomUI
import XCTest

final class PortableGradientSpaceViewTests: XCTestCase {
    private var frames = 0

    override func setUp() {
        super.setUp()
        LoomHostMotion.onNeedsFrame = { [unowned self] in self.frames += 1 }
    }

    override func tearDown() {
        LoomHostMotion.onNeedsFrame = nil
        LoomView.makeSurface = nil
        super.tearDown()
    }

    private func view(_ source: String = "Rect()") throws -> LoomView {
        LoomView(document: try LoomCompiler.compile(source), context: LoomUIContext(theme: .light, localize: { $0 }), frame: CGRect(x: 0, y: 0, width: 30, height: 20), trust: .app)
    }

    func testAFrameIsAskedOnlyWhenASpaceChanges() throws {
        let view = try view()
        view.setGradientSpace("card", offset: 0) { LoomColor(red: $0, green: 0, blue: 0, alpha: 1) }
        frames = 0
        view.setGradientSpaceOffset("card", 0)
        view.setGradientSpaceOffset("other", 3)
        view.removeGradientSpace("other")
        XCTAssertEqual(frames, 0)
        view.setGradientSpaceOffset("card", 1)
        view.removeGradientSpace("card")
        XCTAssertEqual(frames, 2)
    }

    func testTheSurfaceGetsTheSpacesOfItsView() throws {
        var requested: [LoomSurfaceGradientSpaces] = []
        LoomView.makeSurface = { request in
            requested.append(request.gradientSpaces)
            return nil
        }
        let view = try view()
        XCTAssertEqual(requested.count, 1)
        XCTAssertTrue(requested.first === view.gradientSpaces)
    }
}
#endif

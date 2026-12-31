import XCTest
@testable import LoomUI

final class ModalMorphOriginTests: XCTestCase {
    private typealias Origin = ModalMorphOrigin<String, Set<Int>, String>

    private let container = CGRect(x: 99, y: 99, width: 302, height: 202)
    private let start = Origin.Shape(rect: CGRect(x: 40, y: 20, width: 120, height: 40), radius: 10, corners: [1, 2])
    private let current = Origin.Shape(rect: CGRect(x: -12.5, y: 64, width: 96, height: 32), radius: 16, corners: [3])

    private func origin(image: String? = "picture", landsLive: Bool = false) -> Origin {
        var origin = Origin()
        origin.opened(from: landsLive ? nil : start, image: image)
        return origin
    }

    private func assertLanding(_ landing: Origin.Landing?, on shape: Origin.Shape, image: String?, live: String? = nil, line: UInt = #line) {
        XCTAssertEqual(landing?.shape.rect, shape.rect, line: line)
        XCTAssertEqual(landing?.shape.radius, shape.radius, line: line)
        XCTAssertEqual(landing?.shape.corners, shape.corners, line: line)
        XCTAssertEqual(landing?.image, image, line: line)
        XCTAssertEqual(landing?.live, live, line: line)
    }

    func testAnOrdinaryControlIsLandedOnWhereItIsNow() {
        let control = Origin.Control(live: nil, shape: { self.current })
        assertLanding(origin().landing(on: control, container: .zero), on: current, image: "picture")
        assertLanding(origin(image: nil).landing(on: control, container: container), on: current, image: nil)
        assertLanding(Origin().landing(on: control, container: container), on: current, image: nil)
    }

    func testAMissingControlIsReplacedByItsPictureAtTheStart() {
        var reopened = origin()
        assertLanding(reopened.landing(on: nil, container: .zero), on: start, image: "picture")
        reopened.opened(from: current, image: "next")
        assertLanding(reopened.landing(on: nil, container: container), on: current, image: "next")
    }

    func testAMissingControlWithoutAPictureOrAPlaceFades() {
        XCTAssertNil(Origin().landing(on: nil, container: container))
        XCTAssertNil(origin(image: nil).landing(on: nil, container: container))
        XCTAssertNil(origin(landsLive: true).landing(on: nil, container: container))
        var reopened = origin()
        reopened.opened(from: nil, image: "next")
        XCTAssertNil(reopened.landing(on: nil, container: container))
    }

    func testAHeldLiveControlIsLandedOnWithoutItsPicture() {
        var calls: [String] = []
        let control = Origin.Control(live: {
            calls.append("live")
            return "layer"
        }, shape: {
            calls.append("shape")
            return self.current
        })
        assertLanding(origin(landsLive: true).landing(on: control, container: container), on: current, image: nil, live: "layer")
        XCTAssertEqual(calls, ["live", "shape"])
        assertLanding(origin(landsLive: true).landing(on: control, container: CGRect(x: 0, y: 0, width: 1, height: 1)), on: current, image: nil, live: "layer")
    }

    func testALiveControlThatCannotTakeTheModalFades() {
        var asked = 0
        func landing(width: CGFloat = 302, height: CGFloat = 202, layer: String? = "layer") -> Origin.Landing? {
            let control = Origin.Control(live: {
                asked += 1
                return layer
            }, shape: {
                XCTFail("A modal that fades does not measure the control")
                return self.current
            })
            return origin(landsLive: true).landing(on: control, container: CGRect(x: 99, y: 99, width: width, height: height))
        }
        XCTAssertNil(landing(width: 0.99))
        XCTAssertNil(landing(height: 0.99))
        XCTAssertEqual(asked, 0)
        XCTAssertNil(landing(layer: nil))
        XCTAssertEqual(asked, 1)
    }
}

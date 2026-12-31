@testable import LoomUI
import XCTest

final class ModalSourceHoldTests: XCTestCase {
    private final class Source: ModalHeldSource {
        var isHidden = false
        var heldOpacity: Float? = 0.7
        let hostsVisualEffect: Bool

        init(effect: Bool) { hostsVisualEffect = effect }
    }

    func testTheLastOfSeveralHoldsRestoresTheSourceOnce() {
        for effect in [true, false] {
            for first in [0, 1] {
                let source = Source(effect: effect)
                let releases = [LoomDocumentModal.hideSource(source), LoomDocumentModal.hideSource(source)]
                releases[first]()
                releases[first]()
                XCTAssertEqual(source.isHidden, effect)
                XCTAssertEqual(source.heldOpacity, effect ? 0.7 : 0)
                releases[1 - first]()
                XCTAssertFalse(source.isHidden)
                XCTAssertEqual(source.heldOpacity, 0.7)
                source.heldOpacity = 0.2
                releases[1 - first]()
                XCTAssertEqual(source.heldOpacity, 0.2)
            }
        }
    }

    func testAnAlreadyHiddenSourceStaysHiddenAndIsNotKeptAlive() {
        var source: Source? = Source(effect: true)
        weak var removed = source
        source?.isHidden = true
        let release = source.map(LoomDocumentModal.hideSource)
        release?()
        XCTAssertEqual(source?.isHidden, true)
        let again = source.map(LoomDocumentModal.hideSource)
        source = nil
        XCTAssertNil(removed)
        again?()
    }
}

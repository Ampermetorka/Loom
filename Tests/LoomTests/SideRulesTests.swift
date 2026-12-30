@testable import LoomCore
import XCTest

final class SideRulesTests: XCTestCase {
    private let own = LoomCurve(kind: .timing("easeIn"), duration: 0.7, delay: 0.1)

    func testARemovedViewPlaysTheNearestExitUpToItsRoot() {
        let root = Element(node: 0, kind: .zstack), parent = Element(node: 1, kind: .zstack), child = Element(node: 2, kind: .rect)
        (child.parent, parent.parent) = (parent, root)
        func plays(_ transitions: [String], root top: Element, ownFade: LoomCurve? = nil, animation: Double = 0) -> String {
            for (element, transition) in zip([root, parent, child], transitions) { element.updateStyle { $0.transition = transition } }
            switch LoomExit(child, root: top, ownFade: ownFade, animation: animation) {
            case let .transition(side, owner)?: return "\(side.name)\(side.isImmediate ? " at once" : "") of \(owner.node)"
            case let .own(curve)?: return "own \(curve.duration)"
            case let .timed(seconds)?: return "timed \(seconds)"
            case nil: return "nothing"
            }
        }
        XCTAssertEqual(plays(["fade|shrink", "", ""], root: root, ownFade: own, animation: 1), "shrink of 0")
        XCTAssertEqual(plays(["fade|shrink", "|fade", "pop"], root: root), "fade of 1")
        XCTAssertEqual(plays(["fade|shrink", "|fade", "pop|slideLeft"], root: root), "slideLeft of 2")
        XCTAssertEqual(plays(["fade|shrink", "none", ""], root: root, animation: 1), "none at once of 1")
        XCTAssertEqual(plays(["fade|shrink", "", ""], root: parent, ownFade: own, animation: 1), "own 0.7")
        XCTAssertEqual(plays(["fade|shrink", "fade|", "|"], root: parent, animation: 1), "timed 1.0")
        XCTAssertEqual(plays(["fade|shrink", "pop", "fade"], root: parent), "nothing")
    }

    func testATransitionIsReadByItsSigns() {
        for text in ["fädé|shrink", "🙂|shrink@0.5/0.2/easeIn+blur4/0.3+below+x3", "|shrink|grow"] {
            XCTAssertTrue(LoomTransition(text).hasExit, text)
        }
        let exit = LoomTransition("🙂é/0.4|né🙂@0.5/0.2/easeIn+blur4/0.3+below+x3").exit
        XCTAssertEqual(exit?.name, "né🙂")
        XCTAssertEqual(exit?.scale, 0.5)
        XCTAssertEqual(exit?.duration, 0.2)
        XCTAssertEqual(exit?.curve, .easeIn)
        XCTAssertEqual(exit?.blurRadius, 4)
        XCTAssertEqual(exit?.sinksBelowSiblings, true)
    }
}

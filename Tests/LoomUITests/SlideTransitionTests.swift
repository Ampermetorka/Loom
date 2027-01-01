import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class SlideTransitionTests: HostedTransitionTestCase {
    static let behaviors = [
        "1. slideRight enters a hosted view from its own width on the right, additively, with no fade",
        "2. The /duration/spring suffix plays the TGUIKit spring (mass 3, stiffness 1000, damping 500, 0.5 s stretched to the duration)",
        "3. @distance sets the travel and slideBottomFade fades in too, entering from below in the flipped view",
        "4. A hosted view leaves by sliding out opaque and is removed when the slide ends",
        "5. A drawn view slides in and out with the same kinds",
        "6. slideLeft and slideTop travel to the other edges and kinds that are not slides are unchanged",
        "7. A page and its dim in an aboveNatives subtree draw over the other hosted views, and the page keeps its view while it slides out",
    ]

    private func point(_ value: Any?) throws -> CGPoint {
        try XCTUnwrap((value as? NSValue)?.pointValue)
    }

    func testNativeEntersFromItsWidthWithoutAFade() throws {
        let view = try view("slideRight/0.4|")
        open(view)
        let layer = try XCTUnwrap(made["page"]?.view.layer)
        let slide = try XCTUnwrap(layer.animation(forKey: "loom.appear") as? CAKeyframeAnimation, Self.behaviors[0])
        XCTAssertEqual(slide.keyPath, "position", Self.behaviors[0])
        XCTAssertTrue(slide.isAdditive, Self.behaviors[0])
        XCTAssertEqual(try point(slide.values?.first), CGPoint(x: 120, y: 0), Self.behaviors[0])
        XCTAssertEqual(try point(slide.values?.last), .zero, Self.behaviors[0])
        XCTAssertEqual(slide.duration, 0.4, accuracy: 0.0001, Self.behaviors[0])
        XCTAssertNil(layer.animation(forKey: "loom.appearOpacity"), Self.behaviors[0])
    }

    func testSpringSuffixIsTheTGUIKitSpring() throws {
        let view = try view("slideRight/0.4/spring|")
        open(view)
        let layer = try XCTUnwrap(made["page"]?.view.layer)
        let spring = try rows("loom.appear", layer, Self.behaviors[1])
        XCTAssertEqual(spring.seconds, 0.4, accuracy: 0.0001, Self.behaviors[1])
        for (moment, progress) in NativeSoftTransitionTests.soft { XCTAssertEqual(spring.at(moment), 120 * (1 - progress), accuracy: 0.4, Self.behaviors[1]) }
    }

    func testDistanceAndFadeFromBelow() throws {
        let view = try view("slideBottomFade@250/0.2/spring|")
        open(view)
        let layer = try XCTUnwrap(made["page"]?.view.layer)
        let slide = try XCTUnwrap(layer.animation(forKey: "loom.appear") as? CAKeyframeAnimation, Self.behaviors[2])
        XCTAssertEqual(try point(slide.values?.first), CGPoint(x: 0, y: 250), Self.behaviors[2])
        XCTAssertEqual(try rows("loom.appearOpacity", layer, Self.behaviors[2]).at(0), 0, Self.behaviors[2])
    }

    func testNativeLeavesOpaqueAndIsRemovedAfterTheSlide() throws {
        let view = try view("slideRight/0.1|slideRight@200/0.1")
        open(view)
        let page = try XCTUnwrap(made["page"])
        RunLoop.main.run(until: Date().addingTimeInterval(0.2))
        close(view)
        XCTAssertTrue(page.view.superview === view, Self.behaviors[3])
        let layer = try XCTUnwrap(page.view.layer)
        let slide = try XCTUnwrap(layer.animation(forKey: "loom.retireSlide") as? CAKeyframeAnimation, Self.behaviors[3])
        XCTAssertEqual(try point(slide.values?.first), .zero, Self.behaviors[3])
        XCTAssertEqual(try point(slide.values?.last), CGPoint(x: 200, y: 0), Self.behaviors[3])
        XCTAssertNil(layer.animation(forKey: "loom.retire"), Self.behaviors[3])
        waitUntilRemoved(page.view)
        XCTAssertNil(page.view.superview, Self.behaviors[3])
        XCTAssertNil(layer.animation(forKey: "loom.retireSlide"), Self.behaviors[3])
    }

    func testOtherEdgesAndUnchangedKinds() throws {
        let left = try view("slideLeft/0.2|")
        open(left)
        let leftSlide = try XCTUnwrap(made["page"]?.view.layer?.animation(forKey: "loom.appear") as? CAKeyframeAnimation, Self.behaviors[5])
        XCTAssertEqual(try point(leftSlide.values?.first), CGPoint(x: -120, y: 0), Self.behaviors[5])
        made = [:]
        let top = try view("slideTop/0.2|")
        open(top)
        let topSlide = try XCTUnwrap(made["page"]?.view.layer?.animation(forKey: "loom.appear") as? CAKeyframeAnimation, Self.behaviors[5])
        XCTAssertEqual(try point(topSlide.values?.first), CGPoint(x: 0, y: -80), Self.behaviors[5])
        made = [:]
        let grow = try view("grow/0.2|")
        open(grow)
        let scale = try XCTUnwrap(made["page"]?.view.layer?.animation(forKey: "loom.appear") as? CAKeyframeAnimation, Self.behaviors[5])
        XCTAssertEqual(scale.keyPath, "transform", Self.behaviors[5])
        XCTAssertNotNil(made["page"]?.view.layer?.animation(forKey: "loom.appearOpacity"), Self.behaviors[5])
    }

    func testRaisedPageSlidesOutAboveTheOtherNativesAndKeepsItsViewUntilTheSlideEnds() throws {
        let view = try opening("""
                ZStack(alignment: .topLeading) {
                    Rect().background("#000000").opacity(0.5).fillWidth().fillHeight().transition("fade/0.1/easeOut|fade/0.1/easeOut").id("dim")
                    Media("page").fillWidth().fillHeight().transition("slideRight/0.1/spring|slideRight/0.1/spring").id("page")
                }.fillWidth().fillHeight().aboveNatives()
        """, over: "Media(\"scene\").frame(width: 300, height: 100)")
        open(view)
        let page = try XCTUnwrap(made["page"])
        let scene = try XCTUnwrap(made["scene"])
        XCTAssertGreaterThan(try XCTUnwrap(page.view.layer).zPosition, try XCTUnwrap(scene.view.layer).zPosition, Self.behaviors[6])
        XCTAssertEqual(page.view.frame.size, CGSize(width: 300, height: 300), Self.behaviors[6])
        let enter = try XCTUnwrap(page.view.layer?.animation(forKey: "loom.appear") as? CAKeyframeAnimation, Self.behaviors[6])
        XCTAssertEqual(try point(enter.values?.first), CGPoint(x: 300, y: 0), Self.behaviors[6])
        close(view)
        XCTAssertTrue(page.view.superview === view, Self.behaviors[6])
        XCTAssertGreaterThan(try XCTUnwrap(page.view.layer).zPosition, try XCTUnwrap(scene.view.layer).zPosition, Self.behaviors[6])
        XCTAssertNotNil(page.view.layer?.animation(forKey: "loom.retireSlide"), Self.behaviors[6])
        waitUntilRemoved(page.view)
        XCTAssertNil(page.view.superview, Self.behaviors[6])
    }
}

import LoomCompiler
@testable import LoomCore
import XCTest

final class ChildSwapTests: XCTestCase {
    private func swap(_ name: String, animation: Double = 0, rightToLeft: Bool = false, interruptsFlip: Bool = false) throws -> LoomChildSwap {
        try XCTUnwrap(LoomChildSwap(name, animation: animation, rightToLeft: rightToLeft, interruptsFlip: interruptsFlip, at: 1))
    }

    func testAPushMovesBothPagesByTheWidthOfTheContainer() throws {
        let start = try swap("pushFromRight").poses(at: 1), middle = try swap("pushFromRight").poses(at: 1.09), end = try swap("pushFromRight").poses(at: 1.18)
        XCTAssertEqual([start.old.x, start.new.x], [0, 1])
        XCTAssertEqual(middle.new.x - middle.old.x, 1, accuracy: 1e-9)
        XCTAssertLessThan(middle.new.x, 0.5)
        XCTAssertEqual([end.old.x, end.new.x], [-1, 0])
        XCTAssertEqual(try swap("pushFromRight", rightToLeft: true).poses(at: 1).new.x, -1)
        XCTAssertEqual(try swap("pushFromLeft").poses(at: 1).new.x, -1)
    }

    func testAFadeCrossesAndAPageMovesInOverTheOldOne() throws {
        let fade = try swap("fade").poses(at: 1.05), over = try swap("moveInFromTop").poses(at: 1)
        XCTAssertEqual(fade.old.opacity + fade.new.opacity, 1, accuracy: 1e-9)
        XCTAssertEqual([over.old.y, over.old.opacity, over.new.y, over.new.opacity], [0, 1, -1, 1])
    }

    func testACardTurnsTheOldSideAwayAndTheNewOneIn() throws {
        let flip = try swap("flip")
        XCTAssertEqual(flip.card(at: 1), LoomChildSwap.Card(showsOld: true, degrees: 0, scale: 1, shade: 0))
        let cards = stride(from: 1.0, to: 1.4, by: 0.01).compactMap(flip.card)
        XCTAssertTrue(cards.allSatisfy { abs($0.degrees) <= 90 && $0.showsOld == ($0.degrees >= 0) })
        XCTAssertEqual(cards.map(\.showsOld), cards.map(\.showsOld).sorted { $0 && !$1 })
        XCTAssertEqual(cards.map(\.scale).min() ?? 0, LoomCardFlipCurve.minimumScale, accuracy: 0.01)
        XCTAssertTrue(flip.isRunning(at: 1.39))
        XCTAssertFalse(flip.isRunning(at: 1.41))
    }

    func testAFlipOrFadeFadesWhileTheCardTurns() throws {
        XCTAssertTrue(try swap("flipOrFade").flips)
        let second = try swap("flipOrFade", animation: 0.5, interruptsFlip: true)
        XCTAssertTrue(second.fades)
        XCTAssertFalse(second.isRunning(at: 1.21))
        XCTAssertTrue(try swap("flip", interruptsFlip: true).flips)
    }

    func testOnlyContainersThatNameATransitionAreFollowed() throws {
        XCTAssertNil(LoomChildSwap("", animation: 0, rightToLeft: false, interruptsFlip: false, at: 1))
        let document = try LoomCompiler.compile("VStack { ZStack { Rect() }.contentTransition(\"fade\") Text(\"a\").contentTransition(\"fade\") ScrollView { Rect() }.contentTransition(\"fade\") }")
        XCTAssertEqual(zip(document.nodes, document.containerTransitionNodes).filter { $0.1 }.map { $0.0.kind }, [.zstack])
        XCTAssertEqual(try LoomCompiler.compile("VStack { Text(\"a\").contentTransition(\"fade\") }").containerTransitionNodes, [])
    }
}

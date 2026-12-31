@testable import LoomDesktop
@testable import LoomRenderer
import CLoomHost
import LoomCompiler
@testable import LoomCore
import XCTest

final class TextRollTests: DesktopTextTestCase {
    override var size: CGSize { CGSize(width: 320, height: 160) }

    private func element(_ screen: Screen) throws -> Element {
        var found: Element?
        screen.runtime.root.forEachDescendant { if $0.kind == .text { found = found ?? $0 } }
        return try XCTUnwrap(found)
    }

    func testASecretTextRollsAndIsNotRemembered() throws {
        let screen = try Screen(document: LoomCompiler.compile("VStack { Text(\"\").secretText(\"pin\").roll(pending: true, at: 0) }"), title: "", size: size, state: [:])
        screen.setSecretText("4821", for: "pin")
        screen.frame(size, scale: 1, time: 0)
        let block = try XCTUnwrap(screen.privateBlocks.first)
        XCTAssertTrue(loom_text_private_roll_matches(screen.type.privatePage, block, "4,28,22,21"))
        XCTAssertFalse(screen.type.blocks.keys.contains { $0.spans.contains { $0.text == "4821" || $0.text == "0" } })
    }

    func testTheRollStartsWithTimeMedia() throws {
        let screen = try Screen(document: LoomCompiler.compile("""
        import time
        state startedAt = 0.0
        VStack(alignment: .leading) { Text("$1,234.56").roll(pending: startedAt == 0, at: startedAt, duration: 0.8) }
        on play() { startedAt = time.media() }
        """), title: "", size: size, state: [:])
        var uptime = 5000.0
        screen.clock.uptime = { uptime }
        enum Phase: Equatable { case text, pending, rolling(Double) }
        func roll(at time: Double) throws -> Phase {
            uptime = 5000 + time
            screen.frame(size, scale: 1, time: time)
            let page = try XCTUnwrap(screen.hostedPage), item = try XCTUnwrap(page.handles([element(screen)]).first)
            var roll = try XCTUnwrap(page.observe([.string("textRoll"), .int(item.id)]))
            if try XCTUnwrap(roll.byte()) == 0 { return .text }
            return roll.isAtEnd ? .pending : .rolling(try XCTUnwrap(roll.double()))
        }
        XCTAssertEqual(try roll(at: 0), .pending)
        uptime = 5007
        XCTAssertTrue(screen.runtime.handle("play", []))
        XCTAssertEqual(screen.runtime.value(of: "startedAt")?.asDouble ?? 0, 5007, accuracy: 1e-6)
        guard case let .rolling(progress) = try roll(at: 7.4) else { return XCTFail() }
        XCTAssertGreaterThan(progress, 0)
        XCTAssertLessThan(progress, 1)
        XCTAssertEqual(try roll(at: 7.9), .text)
    }
}

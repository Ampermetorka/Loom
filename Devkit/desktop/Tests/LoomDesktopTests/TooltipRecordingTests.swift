@testable import LoomRenderer
import LoomCore
import XCTest

final class TooltipRecordingTests: ScreenTestCase {
    private var screen: Screen!

    override func tearDown() {
        screen = nil
        super.tearDown()
    }

    func testTooltipsFollowTheRecording() throws {
        try EventRecording.replay("tooltips") { event in
            if event.kind == "open" {
                let size = CGSize(width: event.number("width") ?? 0, height: event.number("height") ?? 0)
                screen = try open(event.texts("loom").joined(separator: "\n"), size: size, held: true)
            }
            screen.frame(screen.size, scale: 1, time: event.at)
            try perform(event)
            for _ in 0..<2 { screen.frame(screen.size, scale: 1, time: event.at) }
            return RecordedState(happened: take(), values: state())
        }
    }

    private func perform(_ event: RecordedEvent) throws {
        let p = CGPoint(x: event.number("x") ?? 0, y: event.number("y") ?? 0), button = UInt32(event.number("button") ?? 0)
        switch event.kind {
        case "open", "wait": break
        case "move", "drag": screen.move(p, held: event.kind == "drag")
        case "down": screen.down(p, button: button, clicks: 1, modifiers: 0)
        case "up": screen.up(p, button: button, clicks: 1, modifiers: 0)
        case "wheel": screen.scroll(p, dx: 0, dy: try XCTUnwrap(event.number("dy")), precise: true)
        case "leave": screen.exit()
        case "key": screen.key(try XCTUnwrap(event.text("key")), modifiers: 0)
        case "call": XCTAssertTrue(screen.runtime.handle(try XCTUnwrap(event.text("name")), []))
        case "set":
            let state = try XCTUnwrap(event.text("state"))
            let value: Value = event.text("to").map(Value.string) ?? (state == "gap" ? .int(Int(event.number("to") ?? 0)) : .bool(event.value("to") as? Bool == true))
            screen.change(0) { $0.set(state, value) }
        default: XCTFail("an unknown kind of event: \(event.kind)")
        }
    }

    private func state() -> [(key: String, value: String)] {
        guard let tip = screen.tooltip else { return [] }
        return [("tip", EventRecording.quoted(tip.text)), ("at", "\(EventRecording.number(tip.at.x)) \(EventRecording.number(tip.at.y))")]
    }
}

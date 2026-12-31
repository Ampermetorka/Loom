@_spi(LoomDesktop) @testable import LoomRenderer
import LoomCompiler
@testable import LoomCore
import XCTest

final class TypingRecordingTests: DesktopTextTestCase {
    func testTypingInASecretFieldFollowsTheRecording() throws { try replay("typing-secret") }

    private var screen: Screen!
    private var happened: [String] = []

    override func tearDown() {
        screen = nil
        super.tearDown()
    }

    private func replay(_ name: String) throws {
        try EventRecording.replay(name) { event in
            happened = []
            try perform(event)
            for _ in 0..<2 { screen.frame(screen.size, scale: 1, time: event.at) }
            return RecordedState(happened: happened, values: state(), measured: [])
        }
    }

    private func shown(_ value: Value) -> String {
        if case let .string(text) = value { return EventRecording.quoted(text) }
        return value.text
    }

    private func edit(_ kind: UInt32, _ text: String = "", range: Range<Int>? = nil, selected: Range<Int>? = nil) {
        screen.edit(kind, session: screen.editorSession ?? 0, range: range, text: text, selected: selected)
    }

    private func modifiers(_ event: RecordedEvent) -> UInt32 {
        let bits: [String: UInt32] = ["shift": 1, "ctrl": 18, "alt": 4]
        return event.texts("modifiers").reduce(0) { $0 | (bits[$1] ?? 0) }
    }

    private func perform(_ event: RecordedEvent) throws {
        let text = event.text("text") ?? ""
        func range(_ units: [Double]) -> Range<Int>? { units.count == 2 ? Int(units[0])..<Int(units[1]) : nil }
        switch event.kind {
        case "open":
            screen = try open(event.texts("loom").joined(separator: "\n"), size: CGSize(width: event.number("width") ?? 0, height: event.number("height") ?? 0))
            screen.hear { [unowned self] name, arguments in happened.append(([name] + arguments.map(shown)).joined(separator: " ")) }
        case "set":
            let state = try XCTUnwrap(event.text("state")), value = event.text("to").map(Value.string) ?? .bool(event.value("to") as? Bool == true)
            screen.change(0) { $0.set(state, value) }
        case "focus": if let id = event.text("id") { XCTAssertTrue(screen.focus(on: id)) } else { screen.blurAll() }
        case "type": text.forEach { edit(0, String($0)) }
        case "insert": edit(0, text)
        case "paste": screen.paste(text)
        case "mark": edit(1, text, selected: range(event.numbers("selected")))
        case "unmark": edit(2)
        case "select": edit(3, range: range(["from", "to"].compactMap(event.number)))
        case "key":
            screen.key(try XCTUnwrap(event.text("key")), modifiers: modifiers(event))
        default: XCTFail("an unknown kind of event: \(event.kind)")
        }
    }

    private func state() -> [(key: String, value: String)] {
        var values: [(key: String, value: String)] = []
        if let field = screen.typing, let element = field.element {
            let edit = field.edit
            values = [("focus", element.style.id), ("text", EventRecording.quoted(edit.text)), ("selection", "\(edit.anchor) \(edit.caret)")]
            if let marked = edit.marked { values.append(("marked", "\(marked.lowerBound) \(marked.upperBound)")) }
            values += [("undo", "\(edit.undoDepth)"), ("redo", "\(field.canRedo)")]
        }
        for node in screen.accessNodes() {
            guard let id = elementID(node), !id.isEmpty else { continue }
            let isField = node.role == .field || node.role == .area || node.role == .search
            values.append(("reads." + id, EventRecording.quoted(isField ? node.value : node.label)))
        }
        return values
    }
}

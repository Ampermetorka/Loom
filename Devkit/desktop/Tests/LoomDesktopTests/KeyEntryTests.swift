@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class KeyEntryTests: ScreenTestCase {
    override var size: CGSize { CGSize(width: 200, height: 120) }
    private let inside = CGPoint(x: 30, y: 50), jump: UInt32 = 4
    private var records: [LoomRecord] = []
    private var submitted: [String] = []

    private func open(_ source: String) throws -> Screen {
        let screen = try make(source)
        screen.emitted = { [unowned self] name, args in
            if name == "submit" { submitted.append(args.map(\.text).joined()) } else if case let .record(fields)? = args.first { records.append(fields) }
            return true
        }
        draw(screen)
        return screen
    }

    private func entry(text: String = "12.5", selection: [Int] = [4, 4], modifiers: String = "") throws -> Screen {
        try open("""
        state amount = "\(text)"
        state sel = \(selection)
        state on = false
        VStack(spacing: 0, alignment: .leading) {
            TextField("Before").frame(width: 200, height: 40).id("before")
            KeyEntry(text: amount, selection: sel).frame(width: 200, height: 40).id("entry")
                .accessibility(label: "Amount", value: amount + " coins")\(modifiers)
                .onChange { emit("edit", newValue) }.onTap { emit("submit", amount) }
            TextField("After").frame(width: 200, height: 40).id("after")
        }
        """)
    }

    private func draw(_ screen: Screen) { screen.frame(size, scale: 1, time: 0) }

    private func click(_ screen: Screen, _ p: CGPoint, clicks: Int = 1, modifiers: UInt32 = 0) {
        screen.click(p, clicks: clicks, modifiers: modifiers)
        draw(screen)
    }

    private func focused(_ screen: Screen) throws -> UInt32 {
        var session: UInt32?
        screen.onFieldSync = { field, _ in session = field?.session }
        click(screen, inside)
        records = []
        return try XCTUnwrap(session)
    }

    private var log: [String] {
        records.map { fields in
            let kind = fields["kind"]?.text ?? ""
            switch kind {
            case "insert", "paste", "set": return kind + ":" + (fields["text"]?.text ?? "")
            case "command": return (fields["name"]?.text ?? "") + (fields["shift"]?.isTruthy == true ? "+shift" : "")
            case "focus": return fields["focused"]?.isTruthy == true ? "focus" : "blur"
            default: return kind
            }
        }
    }

    func testTheInputMethodGetsNoText() throws {
        let screen = try entry(), session = try focused(screen)
        var seen: [String] = []
        screen.onFieldSync = { field, _ in seen.append(field?.edit.text ?? "none") }
        screen.edit(1, session: session, range: nil, text: "に", selected: nil)
        screen.edit(2, session: session, range: nil, text: "", selected: nil)
        screen.edit(3, session: session, range: 0..<2, text: "", selected: nil)
        screen.edit(0, session: session, range: nil, text: "", selected: nil)
        screen.edit(0, session: session + 1, range: nil, text: "9", selected: nil)
        screen.edit(1, session: session, range: nil, text: "9", selected: nil)
        XCTAssertEqual(log, [])
        XCTAssertNil(screen.index(session, inside))
        XCTAssertEqual(screen.caret(session, 0..<0), CGRect(x: 0, y: 40, width: 200, height: 40))
        XCTAssertEqual(screen.fieldFrame(session), CGRect(x: 0, y: 40, width: 200, height: 40))
        XCTAssertNil(screen.fieldFrame(session + 1))
        screen.edit(0, session: session, range: nil, text: "9", selected: nil)
        screen.key("backspace", modifiers: 0)
        screen.key("left", modifiers: 0)
        screen.key("enter", modifiers: 0)
        XCTAssertEqual(log, ["insert:9", "deleteBackward", "left"])
        XCTAssertEqual(submitted, ["12.5"])
        XCTAssertEqual(Set(seen), [""])
    }
}

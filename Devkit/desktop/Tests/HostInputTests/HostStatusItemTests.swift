#if os(Linux) || os(Windows)
import CLoomHost
@testable import HostInput
import PlatformServices
import XCTest

final class HostStatusItemTests: XCTestCase {
    private var delivered: [() -> Void] = []

    private func item() -> HostStatusItem { HostStatusItem { [unowned self] in delivered.append($0) } }

    func testTheMenuIsPackedInOrderWithItsNestingAndNames() {
        let (entries, text) = HostStatusItem.pack([
            PlatformStatusMenuItem(id: "open", title: "Open"),
            .separator(id: "line"),
            PlatformStatusMenuItem(id: "mute", title: "Звук", isChecked: true, children: [PlatformStatusMenuItem(id: "cafe\u{301}", title: "1 hour")]),
            PlatformStatusMenuItem(id: "quit", title: "Quit", isEnabled: false),
        ])
        func read(_ string: LoomTrayString) -> [UInt8] { Array(text[string.start ..< string.end]) }
        XCTAssertEqual(entries.map(\.children), [0, 0, 1, 0, 0])
        XCTAssertEqual(entries.map { read($0.name) }, ["open", "line", "mute", "cafe\u{301}", "quit"].map { Array($0.utf8) })
        XCTAssertEqual(entries.map { read($0.key) }, ["open", "line", "mute", "caf\u{e9}", "quit"].map { Array($0.utf8) })
        XCTAssertEqual(entries.map { read($0.label) }, ["Open", "", "Звук", "1 hour", "Quit"].map { Array($0.utf8) })
        XCTAssertEqual(entries.map { [$0.separator, $0.checked, $0.enabled] }, [[false, false, true], [true, false, false], [false, true, true], [false, false, true], [false, false, false]])
    }

    func testClicksAreDeliveredUntilTheItemIsRemoved() {
        let tray = item()
        var heard: [String] = []
        tray.onActivate = { heard.append("activate") }
        tray.onSecondaryActivate = { heard.append("secondary") }
        tray.onMenuAction = { heard.append($0) }
        tray.receive(2)
        tray.receive(3)
        tray.receive(4, name: "open")
        tray.receive(5)
        XCTAssertEqual(heard, [])
        delivered.forEach { $0() }
        XCTAssertEqual(heard, ["activate", "secondary", "open"])
        tray.receive(2)
        tray.remove()
        delivered[3]()
        XCTAssertEqual(heard.count, 3)
    }
}
#endif

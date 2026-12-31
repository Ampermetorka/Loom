import LoomCore
import XCTest
@testable import LoomUI

final class DropReceiverTests: XCTestCase {
    private struct Operation: OptionSet, Equatable {
        let rawValue: Int
        static let copy = Operation(rawValue: 1)
        static let link = Operation(rawValue: 2)
    }

    private struct Drag {
        var id = ""
        var files = ["/a"]
    }

    private final class Receiver: LoomDropReceiver {
        static var dropCopy: Operation { .copy }
        var carriedDrop: LoomDropContents?
        var hasDropInput = false
        var input: Operation?
        var calls: [String] = []
        var page: [String] = []
        private var over = ""

        func pageDrop(_ contents: LoomDropContents, phase: String, drag: Drag?) -> Bool {
            page.append("\(phase) \(drag?.id ?? "-") \(contents.files.count)")
            if let drag { over = drag.id }
            return over == "a" && contents.kinds != 0 && phase != "leave"
        }

        func dropContents(_ drag: Drag) -> LoomDropContents { LoomDropContents(kinds: drag.files.isEmpty ? 0 : DropKinds.files, files: drag.files) }
        func inputDropOperation(_ drag: Drag) -> Operation? { input }
        func performInputDrop(_ drag: Drag) -> Bool? { input.map { _ in calls.append("input drop"); return false } }
        func endInputDrop() { calls.append("input end") }
    }

    func testADragIsFollowedAndLandsOnItsElement() {
        let receiver = Receiver()
        XCTAssertEqual(receiver.dropEntered(Drag(id: "b")), [])
        XCTAssertTrue(receiver.dropPrepared(Drag(id: "a")))
        XCTAssertEqual(receiver.dropMoved(Drag(id: "a")), .copy)
        XCTAssertTrue(receiver.dropPerformed(Drag(id: "a")))
        XCTAssertEqual(receiver.page, ["over b 1", "over a 1", "land a 1", "leave - 1"])
        XCTAssertNil(receiver.carriedDrop)
        XCTAssertFalse(receiver.dropPerformed(Drag(id: "a")))
        XCTAssertFalse(receiver.dropPrepared(Drag(id: "a")))
    }

    func testLeavingEndsEveryPartOnce() {
        let receiver = Receiver()
        XCTAssertEqual(receiver.dropEntered(Drag(id: "a")), .copy)
        receiver.dropEnded()
        receiver.dropEnded()
        XCTAssertEqual(receiver.page, ["over a 1", "leave - 1"])
        XCTAssertEqual(receiver.calls, ["input end", "input end"])
        XCTAssertEqual(receiver.dropMoved(Drag(id: "a")), [])
    }

    func testTheInputComesBeforeTheDocument() {
        let receiver = Receiver()
        receiver.input = .link
        XCTAssertEqual(receiver.dropEntered(Drag(id: "a")), .link)
        XCTAssertNil(receiver.carriedDrop)
        XCTAssertFalse(receiver.dropPerformed(Drag(id: "a")))
        XCTAssertEqual(receiver.calls, ["input drop", "input end"])
        receiver.input = nil
        XCTAssertFalse(receiver.dropPrepared(Drag(id: "a")))
        receiver.hasDropInput = true
        XCTAssertTrue(receiver.dropPrepared(Drag(id: "a")))
        XCTAssertTrue(receiver.page.isEmpty)
    }

    func testANewDragEndsTheOneBefore() {
        let receiver = Receiver()
        XCTAssertEqual(receiver.dropEntered(Drag(id: "a")), .copy)
        XCTAssertEqual(receiver.dropEntered(Drag(id: "a", files: [])), [])
        XCTAssertEqual(receiver.page, ["over a 1", "leave - 1", "over a 0"])
    }
}

#if LOOM_PORTABLE
import LoomCompiler
import LoomCore
@testable import LoomNavigation
@testable import LoomUI
import XCTest

final class ModalInputTests: HeldMotionTestCase {
    private let first = LoomViewWindow(size: CGSize(width: 800, height: 600)), second = LoomViewWindow(size: CGSize(width: 800, height: 600))
    private lazy var document = try! LoomCompiler.compile("state modal = nil\nstate requested = nil\nstate bw = 0\nstate bh = 0\nSpacer().frame(width: bw, height: bh).id(\"modal.container\")")
    private var heard: [String] = []

    override func tearDown() {
        TestSheet.closeAll()
        super.tearDown()
    }

    private func open(_ name: String, in window: LoomViewWindow, _ facts: LoomRecord = ["animated": false, "closable": false]) -> TestSheet {
        let sheet = TestSheet(document, facts)
        sheet.takesEscape = false
        sheet.heard = { [unowned self] in heard.append("\(name) \($0)") }
        sheet.open(in: window)
        return sheet
    }

    private func hears(_ window: LoomHostWindow?) -> [String] {
        [HostEvent(.keyDown, in: window, key: 53), HostEvent(.keyDown, in: window, key: 36), HostEvent(.keyDown, in: window, key: 76), HostEvent(.keyDown, in: window),
         HostEvent(.primaryDown, in: window, key: 53), HostEvent(.secondaryDown, in: window, key: 53)].map { event in
            heard = []
            let taken = LoomView.input.offer(event)
            return (heard + (taken ? ["taken"] : ["passed"])).joined(separator: ", ")
        }
    }

    private func all(_ name: String) -> [String] { ["\(name) askEscape, taken", "\(name) askReturn, passed", "\(name) askReturn, passed", "passed", "passed", "passed"] }
    private let passed = Array(repeating: "passed", count: 6)

    func testInputGoesToTheTopSheetOfItsWindow() {
        let below = open("below", in: first), above = open("above", in: first), elsewhere = open("elsewhere", in: second)
        XCTAssertEqual(hears(first), all("above"))
        XCTAssertEqual(hears(second), all("elsewhere"))
        XCTAssertEqual(hears(nil), passed)
        XCTAssertEqual(hears(LoomViewWindow(size: CGSize(width: 10, height: 10))), passed)
        above.close()
        awaitMain()
        XCTAssertEqual(hears(first), all("below"))
        for sheet in [below, elsewhere] { sheet.close() }
        awaitMain()
        XCTAssertEqual(hears(first) + hears(second), passed + passed)
    }

    func testAPassivePreviewTakesOnlyEscape() {
        let below = open("below", in: first), preview = open("preview", in: first, ["animated": false, "closable": false, "focus": .null, "keys": false])
        XCTAssertEqual(hears(first), ["preview askEscape, taken"] + all("below").dropFirst())
        withExtendedLifetime((below, preview)) {}
    }

    func testAPressLeavesAClosingSheetAtOnceAndGoesToTheOneBelow() {
        let below = open("below", in: first, ["animated": false, "redirects": true]), closing = open("above", in: first)
        closing.close()
        XCTAssertTrue(closing.isClosing && !closing.isClosed)
        XCTAssertEqual(hears(first).suffix(2), ["above closed, below close, passed", "below close, passed"])
        XCTAssertTrue(closing.isClosed)
        withExtendedLifetime(below) {}
    }

    func testWhileTextIsComposedOnlyAPressIsHeard() {
        let sheet = open("only", in: first, ["animated": false, "closable": false, "redirects": true]), system = TestWindowSystem()
        first.system = system
        system.isComposingText = true
        XCTAssertEqual(hears(first), passed.dropLast(2) + ["only close, passed", "only close, passed"])
        system.isComposingText = false
        XCTAssertEqual(hears(first).prefix(3), all("only").prefix(3))
        withExtendedLifetime(sheet) {}
    }
}
#endif

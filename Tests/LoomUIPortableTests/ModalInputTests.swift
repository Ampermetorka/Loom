#if LOOM_PORTABLE
import LoomCompiler
@testable import LoomNavigation
@testable import LoomUI
import XCTest

final class ModalInputTests: HeldMotionTestCase {
    private typealias Modal = LoomDocumentModal

    private let first = LoomViewWindow(size: CGSize(width: 800, height: 600)), second = LoomViewWindow(size: CGSize(width: 800, height: 600))
    private var names: [ObjectIdentifier: String] = [:]
    private var answer = LoomDocumentModal.KeyResult.invoked
    private var heard: [String] = []

    override func setUp() {
        super.setUp()
        let bind = Modal.Host().bind
        Modal.host.bind = { [unowned self] window, modal, keys, content in
            let name = names[ObjectIdentifier(content)] ?? ""
            func key(_ key: String) -> () -> Modal.KeyResult { { [unowned self] in heard.append("\(name) \(key)"); return answer } }
            guard keys.closingPress == nil else { return bind(window, modal, .init(enter: keys.enter, closingPress: { [unowned self] in heard.append("\(name) closing") }), content) }
            bind(window, modal, .init(any: key("key"), escape: key("escape"), enter: key("return"), pointer: key("press")), content)
        }
    }

    override func tearDown() {
        Modal.host = .init()
        for modal in Modal.presented { modal.dismiss(.noneDelayed(duration: 0)) }
        super.tearDown()
    }

    private func open(_ name: String, in window: LoomViewWindow, passive: Bool = false) throws -> LoomDocumentModal {
        let content = TestModalContent(try LoomCompiler.compile("state requested = nil\nstate bw = 0\nstate bh = 0\nSpacer().frame(width: bw, height: bh).id(\"modal.container\")"))
        names[ObjectIdentifier(content)] = name
        if passive { (content.modalTraits.focus, content.modalTraits.handlesAllEvents) = (nil, false) }
        let modal = LoomDocumentModal(content: content, window: window, animated: false)
        modal.show()
        XCTAssertEqual(modal.rootView.isPassivePreview, passive)
        return modal
    }

    private func hears(_ window: LoomHostWindow?) -> [String] {
        [HostEvent(.keyDown, in: window, key: 53), HostEvent(.keyDown, in: window, key: 36), HostEvent(.keyDown, in: window, key: 76), HostEvent(.keyDown, in: window),
         HostEvent(.primaryDown, in: window, key: 53), HostEvent(.secondaryDown, in: window, key: 53)].map { event in
            heard = []
            let taken = LoomView.input.offer(event)
            return (heard + (taken ? [] : ["passed"])).joined(separator: ", ")
        }
    }

    private func all(_ name: String) -> [String] { ["escape", "return", "return", "key", "press", "press"].map { "\(name) \($0)" } }
    private let passed = Array(repeating: "passed", count: 6)

    func testInputGoesToTheTopModalOfItsWindow() throws {
        let below = try open("below", in: first), above = try open("above", in: first), elsewhere = try open("elsewhere", in: second)
        XCTAssertEqual(hears(first), all("above"))
        XCTAssertEqual(hears(second), all("elsewhere"))
        XCTAssertEqual(hears(nil), passed)
        XCTAssertEqual(hears(LoomViewWindow(size: CGSize(width: 10, height: 10))), passed)
        above.dismiss(.noneDelayed(duration: 0))
        awaitMain(after: 0.05)
        XCTAssertEqual(hears(first), all("below"))
        for modal in [below, elsewhere] { modal.dismiss(.noneDelayed(duration: 0)) }
        awaitMain(after: 0.05)
        XCTAssertEqual(hears(first) + hears(second), passed + passed)
    }

    func testAPassivePreviewTakesOnlyEscape() throws {
        let below = try open("below", in: first), preview = try open("preview", in: first, passive: true)
        XCTAssertEqual(hears(first), ["preview escape"] + all("below").dropFirst())
        withExtendedLifetime((below, preview)) {}
    }

    func testAClosingModalHearsThePressBeforeTheModalBelow() throws {
        let below = try open("below", in: first), closing = try open("above", in: first)
        closing.dismiss(.noneDelayed(duration: 1))
        XCTAssertTrue(closing.isClosing)
        XCTAssertEqual(hears(first), all("below").dropLast(2) + Array(repeating: "above closing, below press", count: 2))
        withExtendedLifetime(below) {}
    }

    func testOnlyAnInvokedHandlerTakesTheInput() throws {
        let modal = try open("only", in: first)
        for result in [LoomDocumentModal.KeyResult.rejected, .invokeNext] {
            answer = result
            XCTAssertEqual(hears(first), all("only").map { "\($0), passed" })
        }
        withExtendedLifetime(modal) {}
    }

    func testWhileTextIsComposedOnlyAPressIsHeard() throws {
        let modal = try open("only", in: first), system = TestWindowSystem()
        first.system = system
        system.isComposingText = true
        XCTAssertEqual(hears(first), passed.dropLast(2) + all("only").suffix(2))
        system.isComposingText = false
        XCTAssertEqual(hears(first), all("only"))
        withExtendedLifetime(modal) {}
    }

    func testBindingAgainReplacesTheMonitor() throws {
        let modal = try open("only", in: first), content = try XCTUnwrap(modal.content), host = Modal.Host()
        host.bind(first, modal, .init(escape: { [unowned self] in heard.append("again"); return .rejected }), content)
        XCTAssertEqual(hears(first), ["again, passed"] + passed.dropFirst())
        host.unbind(first, modal)
        XCTAssertEqual(hears(first), passed)
    }
}
#endif

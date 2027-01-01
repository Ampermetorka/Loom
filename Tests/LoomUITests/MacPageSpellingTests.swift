import AppKit
import XCTest
import LoomApp
import LoomCompiler
import LoomCore
import LoomCoreAnimationCA
@testable import LoomUI

final class MacPageSpellingTests: XCTestCase {
    private var heard: [String] = [], asked: Set<NSTextCheckingTypes> = [], switches = LoomPageChecking(isSpelling: true, isCorrection: true, isQuotes: true, isDashes: true, isReplacement: true)

    override func setUp() {
        LoomPageChecking.app = ({ [unowned self] in switches }, { [unowned self] in switches = $0 })
    }

    override func tearDown() {
        LoomPageChecking.app = nil
    }

    private func show(_ fields: String, standIn: Bool = true, private secret: String? = nil, _ body: (LoomApplicationPage, LoomMacPageView, NSWindow) throws -> Void) throws {
        try showDirectPage(fields, private: secret, prepare: { [unowned self] host in
            guard standIn else { return }
            host.textChecker = { [unowned self] text, range, types, _ in
                heard.append(text)
                asked.insert(types)
                let word = (text as NSString).range(of: "omw", options: [], range: range)
                return word.length == 0 ? [] : [.replacementCheckingResult(range: word, replacementString: "On my way!")]
            }
        }, body)
    }

    private let field = "TextField(\"Name\", text: $name).id(\"name\").lineLimit(3).frame(width: 240, height: 80)"

    private func type(_ text: String, into host: LoomMacPageView) {
        for letter in text { host.insertText(String(letter), replacementRange: NSRange(location: NSNotFound, length: 0)); host.updateNow() }
    }

    private func picture(_ host: LoomMacPageView) throws -> Data {
        host.updateNow()
        let image = try XCTUnwrap(LoomLayerSnapshot.image(of: try XCTUnwrap(host.layer), native: (2, LoomRasterSpace.sRGB)))
        return try XCTUnwrap(image.dataProvider?.data as Data?)
    }

    func testTheSpellCheckerOfTheSystemMarksAndCorrectsAWrongWord() throws {
        try show(field, standIn: false) { app, host, window in
            XCTAssertTrue(host.focusField(id: "name", selectAll: false))
            type("hello wrold", into: host)
            let typing = try picture(host)
            type(" ", into: host)
            XCTAssertNotEqual(try picture(host), typing)
            let rect = window.convertFromScreen(host.firstRect(forCharacterRange: NSRange(location: 8, length: 1), actualRange: nil))
            let event = try XCTUnwrap(NSEvent.mouseEvent(with: .rightMouseDown, location: CGPoint(x: rect.midX, y: rect.midY), modifierFlags: [], timestamp: 0,
                                                         windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
            let guess = try XCTUnwrap(host.menu(for: event)?.items.first { $0.title == "world" })
            XCTAssertTrue(NSApplication.shared.sendAction(try XCTUnwrap(guess.action), to: guess.target, from: guess))
            XCTAssertEqual(app.value(of: "name"), .string("hello world "))
        }
    }

    func testAReplacementOfTheUserIsMadeAtTheEndOfAWord() throws {
        try show(field) { app, host, _ in
            XCTAssertTrue(host.focusField(id: "name", selectAll: false))
            type("omw ", into: host)
            XCTAssertEqual(app.value(of: "name"), .string("On my way! "))
            host.undo(nil)
            XCTAssertEqual(app.value(of: "name"), .string("omw "))
            type("go", into: host)
            XCTAssertEqual(app.value(of: "name"), .string("omw go"))
        }
    }

    func testAPrivateFieldNeverGivesItsTextToTheSpeller() throws {
        let kinds = ["secure(true)", "contentType(\"password\")", "contentType(\"oneTimeCode\")"]
        let others = ["TextField(\"Name\").id(\"name\").lineLimit(3).secretField(\"pin\").frame(width: 240, height: 80)", "CodeField(count: 6).id(\"name\").frame(width: 240, height: 40)"]
        for secret in kinds.map({ field + "." + $0 }) + others {
            try show(field, private: secret) { _, host, _ in
                XCTAssertTrue(host.focusField(id: "name", selectAll: false), secret)
                type("omw 1234 ", into: host)
                XCTAssertEqual(heard, [], secret)
            }
        }
    }

    func testNothingIsAskedUntilTheAppHandsItsSwitchesAndEachSwitchAsksForItsOwn() throws {
        LoomPageChecking.app = nil
        try show(field) { _, host, _ in
            XCTAssertTrue(host.focusField(id: "name", selectAll: false))
            type("omw \" -- ", into: host)
            XCTAssertEqual(heard, [])
        }
        setUp()
        let kinds: [NSTextCheckingResult.CheckingType] = [.spelling, .correction, .quote, .dash, .replacement]
        for (entry, kind) in zip(LoomPageChecking.menu, kinds) {
            switches = LoomPageChecking(isSpelling: false, isCorrection: false, isQuotes: false, isDashes: false, isReplacement: false)
            switches[keyPath: entry.isOn] = true
            asked = []
            try show(field) { _, host, _ in
                XCTAssertTrue(host.focusField(id: "name", selectAll: false))
                type("omw \" -- ", into: host)
                XCTAssertEqual(asked, [kind.rawValue], entry.title)
            }
        }
    }

    func testTheSwitchInTheMenuOfAFieldGoesBackToTheApp() throws {
        try show(field) { _, host, window in
            XCTAssertTrue(host.focusField(id: "name", selectAll: false))
            host.updateNow()
            let event = try XCTUnwrap(NSEvent.mouseEvent(with: .rightMouseDown, location: CGPoint(x: 1, y: 1), modifierFlags: [], timestamp: 0,
                                                         windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
            let menu = try XCTUnwrap(host.menu(for: event))
            let item = try XCTUnwrap(menu.items.compactMap(\.submenu).flatMap(\.items).first { $0.action == NSSelectorFromString("toggleContinuousSpellChecking:") })
            XCTAssertTrue(host.validateUserInterfaceItem(item) && item.state == .on && !menu.items[0].isSeparatorItem)
            XCTAssertTrue(NSApplication.shared.sendAction(try XCTUnwrap(item.action), to: host, from: item))
            XCTAssertFalse(switches.isSpelling)
            XCTAssertTrue(switches.isDashes)
        }
    }

    func testAPageWithoutAFocusedFieldAsksNothing() throws {
        var reads = 0
        LoomPageChecking.app = ({ [unowned self] in reads += 1; return switches }, { [unowned self] in switches = $0 })
        for fields in [field, "Text(name)"] {
            try show(fields) { app, host, window in
                XCTAssertTrue(window.makeFirstResponder(host))
                app.set(["name": "omw wrold "])
                host.updateNow()
                _ = host.menu(for: try XCTUnwrap(NSEvent.mouseEvent(with: .rightMouseDown, location: CGPoint(x: 1, y: 1), modifierFlags: [], timestamp: 0,
                                                                    windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)))
                XCTAssertEqual(heard, [], fields)
                XCTAssertEqual(reads, 0, fields)
            }
        }
    }
}

extension XCTestCase {
    func showDirectPage(_ fields: String, private secret: String?, prepare: (LoomMacPageView) -> Void,
                        _ body: (LoomApplicationPage, LoomMacPageView, NSWindow) throws -> Void) throws {
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = "field"
        let app = LoomApplicationPage(id: "field", document: try LoomCompiler.compile("state name = \"\"\n" + fields), context: context, initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 260, height: 100), trust: .app)
        var host = try XCTUnwrap(app.platformView as? LoomMacPageView)
        if let secret {
            host = LoomMacPageView(page: try XCTUnwrap(app.page), document: try LoomCompiler.compile("state name = \"\"\n" + secret), context: context,
                                   values: [:], frame: host.frame, images: nil)
        }
        let window = NSWindow(contentRect: host.frame, styleMask: .borderless, backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        window.contentView = host
        defer { app.page?.close(); window.close() }
        prepare(host)
        app.startSources()
        host.layoutSubtreeIfNeeded()
        try body(app, host, window)
    }
}

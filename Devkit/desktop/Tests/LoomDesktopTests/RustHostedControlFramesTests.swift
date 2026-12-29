#if os(Linux) || os(Windows)
import LoomCompiler
import LoomCore
@testable import LoomDesktop
import LoomNavigation
@testable import LoomRenderer
@testable import LoomUI
import XCTest

final class RustHostedControlFramesTests: DesktopStageTextTestCase {
    private let size = CGSize(width: 240, height: 120)

    override func setUp() {
        super.setUp()
        hold(Desktop.drawsFrames, true) { Desktop.drawsFrames = $0 }
        hold(RustHostedPage.isOn, true) { RustHostedPage.isOn = $0 }
        hold(Screen.rollsWheel, false) { Screen.rollsWheel = $0 }
    }

    private func draw(_ screen: Screen, at time: Double = 1) {
        screen.frame(size, scale: 1, time: time)
        XCTAssertTrue(screen.drawsRustPage, screen.fallbackReason ?? "")
    }

    func testTheMenuOpensOnTheTitleScrolledUnderThePointer() throws {
        let document = try LoomCompiler.compile("""
        VStack(spacing: 0) {
            for i in [7, 42] key i {
                Segments(titles: ["Media", "Files", "GIFs"], selected: 0, fit: true)
                    .onMenu { emit("menu", i, segment) }.glass(radius: 20)
                    .padding(h: 50, v: 10).frame(width: 236, height: 60).id("tabs")
            }
        }
        """)
        for rtl in [false, true] {
            let screen = try Screen(document: document, title: "", size: size, state: [:], rightToLeft: rtl)
            screen.clock.uptime = { 0 }
            var menus: [[String]] = []
            screen.hear { _, args in menus.append(args.map(\.text)) }
            draw(screen)
            screen.wakeForReading()
            var strips: [Element] = []
            screen.runtime.root.forEachDescendant { if $0.kind == .segments { strips.append($0) } }
            let other = try XCTUnwrap(strips.first), tabs = try XCTUnwrap(strips.dropFirst().first)
            let before = screen.segmentFrames(of: tabs), bounds = tabs.layerFrame
            XCTAssertEqual(before.count, 3)
            XCTAssertLessThan(before.map(\.width).reduce(0, +), tabs.frame.width)
            XCTAssertTrue(screen.scrollsTitles(tabs))
            let point = screen.layer(tabs).apply(CGPoint(x: rtl ? 14 : bounds.width - 14, y: bounds.height / 2))
            XCTAssertTrue(screen.strip(at: point) === tabs)
            _ = screen.scroll(point, dx: rtl ? 1000 : -1000, dy: 0, precise: false)
            draw(screen, at: 1.1)
            XCTAssertNotEqual(screen.segmentFrames(of: tabs), before)
            XCTAssertEqual(screen.segmentFrames(of: other), before)
            XCTAssertEqual(screen.opensMenu(at: point), true)
            XCTAssertEqual(menus, [["42", "2"]])
        }
    }

    func testTheGapBetweenGlassPillsHasNoMenuIndex() throws {
        hold(GlassSetting.requested, .gpui) { GlassSetting.requested = $0 }
        hold(GlassSetting.supported, { true }) { GlassSetting.supported = $0 }
        hold(GlassSetting.systemReducesTransparency, false) { GlassSetting.systemReducesTransparency = $0 }
        let document = try LoomCompiler.compile("""
        state dim = false
        ZStack {
            Segments(titles: ["One", "Two"], selected: 0, glassSize: "xl")
                .onMenu { emit("menu", segment) }.frame(width: 200, height: 60).opacity(dim ? 0.5 : 1).id("tabs")
        }.frame(width: 240, height: 120).background(.background)
        """)
        let screen = try Screen(document: document, title: "", size: size, state: [:])
        var menus: [String] = []
        screen.hear { _, args in menus += args.map(\.text) }
        _ = try captureData(size, 1, frame: { screen.frame(self.size, scale: $0, time: 1) })
        XCTAssertTrue(screen.drawsRustPage, screen.fallbackReason ?? "")
        screen.wakeForReading()
        let tabs = try element(screen, "tabs")
        let frames = screen.segmentFrames(of: tabs)
        let first = try XCTUnwrap(frames.first), last = try XCTUnwrap(frames.last)
        XCTAssertEqual(first.height, 28)
        XCTAssertEqual(last.minX - first.maxX, 5)
        XCTAssertFalse(screen.scrollsTitles(tabs))
        let gap = CGPoint(x: first.maxX + 2, y: first.midY)
        XCTAssertEqual(screen.opensMenu(at: screen.layer(tabs).apply(gap)), true)
        XCTAssertEqual(menus, ["-1"])
        screen.runtime.set("dim", .bool(true))
        draw(screen, at: 2)
        let flat = screen.segmentFrames(of: tabs)
        XCTAssertEqual(flat.first?.height, 54)
        XCTAssertEqual(flat.first?.maxX, flat.last?.minX)
    }

    func testShareFindsTheWholeRecipientAtTheEdgeOfTheScrolledField() throws {
        let people = (0..<10).map { "[\"id\": \(4294967296 + $0), \"title\": \"Jo\"]" }.joined(separator: ", ")
        let document = try LoomCompiler.compile("""
        state text = ""
        HStack(spacing: 0) {
            for i in [7, 42] key i {
                TokenField("To", text: $text, tokens: [\(people)]).padding(6).frame(width: 96, height: 80).id("to" + str(i))
            }
        }
        """)
        let previous = LoomView.interfaceRightToLeft
        defer { LoomView.setInterfaceRightToLeft(previous) }
        for rtl in [false, true] {
            LoomView.setInterfaceRightToLeft(rtl)
            let window = LoomViewWindow(size: size)
            defer { withExtendedLifetime(window) {} }
            let view = LoomView(document: document, frame: window.root.bounds, trust: .app)
            window.root.addSubview(view)
            let screen = try XCTUnwrap(view.surface as? Screen)
            screen.clock.uptime = { 0 }
            view.updateNow()
            draw(screen)
            let field = try XCTUnwrap(view.element(id: "to42")), other = try XCTUnwrap(view.element(id: "to7"))
            let bounds = view.rect(of: field), id: Int64 = 4294967296
            let layout = field.textLayout
            let first = try XCTUnwrap(view.tokenRect(field, token: id))
            XCTAssertTrue(field.textLayout === layout)
            XCTAssertEqual(rtl ? bounds.maxX - first.maxX : first.minX - bounds.minX, 11)
            XCTAssertEqual(first.minY - bounds.minY, 10)
            XCTAssertEqual(first.height, 22)
            XCTAssertNil(view.tokenRect(field, token: 0))
            let neighbour = try XCTUnwrap(view.tokenRect(other, token: id))
            _ = screen.scroll(CGPoint(x: bounds.midX, y: bounds.midY), dx: 0, dy: -18, precise: true)
            XCTAssertEqual(view.tokenRect(field, token: id), first.offsetBy(dx: 0, dy: -18))
            XCTAssertEqual(view.tokenRect(other, token: id), neighbour)
        }
    }

    func testTheHostCanRemoveOneOfTwoMatchingChipsBeforeTheNextFrame() throws {
        let document = try LoomCompiler.compile("""
        state query = ""
        TokenField("To", text: $query, tokens: [["id": 7, "title": "Ann"], ["id": 7, "title": "Jo"]])
            .onRemove { emit("remove", id) }.frame(width: 220, height: 44).id("people")
        """)
        let screen = try Screen(document: document, title: "", size: size, state: [:])
        var removed: [String] = []
        screen.hear { _, args in removed += args.map(\.text) }
        draw(screen)
        screen.wakeForReading()
        let field = try element(screen, "people")
        let first = try XCTUnwrap(screen.tokenRect(field, token: 7))
        screen.click(screen.layer(field).apply(CGPoint(x: first.maxX - 14.5, y: first.midY)))
        XCTAssertEqual(removed.first, "7")
        XCTAssertEqual(try XCTUnwrap(screen.tokenRect(field, token: 7)).minX, first.maxX + 5)
    }
}
#endif

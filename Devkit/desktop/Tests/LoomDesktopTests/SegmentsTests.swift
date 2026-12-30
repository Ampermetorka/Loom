@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class SegmentsTests: ScreenTestCase {
    override func setUpWithError() throws { prepareDesktopText() }

    private func open(_ source: String, _ size: CGSize = CGSize(width: 400, height: 60), rightToLeft: Bool = false, state: [String: Value] = [:]) throws -> (screen: Screen, segments: Element) {
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: state, rightToLeft: rightToLeft)
        screen.frame(size, scale: 1, time: 0)
        var found: Element?
        screen.runtime.root.forEachDescendant { if $0.kind == .segments { found = $0 } }
        return (screen, try XCTUnwrap(found))
    }

    private func shot(_ body: String) throws -> Data {
        return try pictureData(body, CGSize(width: 200, height: 60))
    }

    private static let folders = "Segments(titles: [\"Personal\", \"Work and projects\", \"Channels\", \"Groups\", \"Unread messages\", \"Archive\"], binding: $folder).frame(width: 300)"

    func testASwipeThatTurnsThePageGoesOnOverTheTitles() throws {
        let size = CGSize(width: 300, height: 100)
        let (screen, segments) = try open("state folder = 0\nstate page = 0\nZStack { Pager(selection: $page) { Rect(); \(Self.folders) }.frame(width: 300, height: 100) }", size)
        for step in 1...8 {
            screen.scroll(CGPoint(x: 280, y: 50), dx: -20, dy: 0, precise: true)
            screen.frame(size, scale: 1, time: Double(step) / 60)
        }
        XCTAssertEqual(screen.segmentFrames(of: segments).first?.minX, 3)
        screen.frame(size, scale: 1, time: 5)
        XCTAssertEqual(screen.runtime.value(of: "page"), .int(1))
        XCTAssertTrue(screen.scrollsTitles(segments))
        let rest = screen.segmentFrames(of: segments)
        XCTAssertEqual(rest.first?.minX, 3)
        screen.scroll(CGPoint(x: 280, y: 50), dx: -20, dy: 0, precise: true)
        screen.frame(size, scale: 1, time: 5.1)
        XCTAssertEqual(screen.segmentFrames(of: segments), rest.map { $0.offsetBy(dx: -20, dy: 0) })
    }

    func testAScreenReaderRevealScrollsAStripToItsTitle() throws {
        let size = CGSize(width: 300, height: 60)
        let (screen, segments) = try open("state folder = 0\nZStack { \(Self.folders) }", size)
        XCTAssertGreaterThan(try XCTUnwrap(screen.segmentFrames(of: segments).last).maxX, 300)
        let last = try XCTUnwrap(screen.accessNodes().first { $0.role == .radioButton && $0.part == 5 })
        screen.perform(last, .reveal, value: 0, text: "")
        screen.frame(size, scale: 1, time: 1)
        XCTAssertLessThanOrEqual(try XCTUnwrap(screen.segmentFrames(of: segments).last).maxX, 300)
    }

    private func effects() {
        keepGlass()
        (GlassSetting.requested, GlassSetting.supported, GlassSetting.systemReducesTransparency) = (.gpui, { true }, false)
    }

    func testARotatedControlWithAPathKeepsItsPlate() throws {
        effects()
        let source = #"ZStack { Segments(titles: ["One", "Two"], selected: 0).pathData("M0 0 L200 0 L200 40 Z").rotation(10) }"#
        let shown = try shot(source)
        GlassSetting.requested = .flat
        XCTAssertEqual(shown, try shot(source))
    }

    func testAGlassControlIsACapsule() throws {
        effects()
        let (screen, segments) = try open("ZStack { Segments(titles: [\"One\", \"Two\"], selected: 0).glass(appearance: \"dark\") }")
        XCTAssertEqual(try XCTUnwrap(GlassLook.of(segments, screen.type.palette, keyWindow: true, pressed: false)).radius, 999)
        XCTAssertEqual(segments.glassBackdrop.fields?["appearance"]?.text, "dark")
        let plain = try open("ZStack { Segments(titles: [\"One\"], selected: 0) }")
        XCTAssertEqual(try XCTUnwrap(GlassLook.of(plain.segments, plain.screen.type.palette, keyWindow: true, pressed: false)).radius, 999)
    }

    func testVariableBlurUsesTheTintOnlyWithGlass() throws {
        keepGlass()
        GlassSetting.requested = .flat
        let control = #"Segments(titles: ["One", "Two"], selected: 0)"#
        let blur = #".backdrop(material: "variableBlur", fade: "top")"#
        let tinted = ##".backdrop(material: "variableBlur", fade: "top", tint: "#5d8ce8")"##
        func draw(_ modifiers: String) throws -> Data {
            try shot("ZStack { \(control)\(modifiers) }")
        }
        let segments = try open("ZStack { \(control)\(tinted) }").segments
        XCTAssertEqual(segments.glassBackdrop, .null)
        XCTAssertEqual(try draw(tinted), try draw(blur))
        XCTAssertEqual(try draw(tinted + ".rotation(10)"), try draw(".rotation(10)"))
        effects()
        XCTAssertTrue(LoomSegmentsGeometry.isTinted(segments.segmentBackdrop))
        XCTAssertEqual(segments.glassBackdrop.fields?["material"]?.text, "glass")
        GlassSetting.systemReducesTransparency = true
        XCTAssertEqual(segments.glassBackdrop, .null)
    }
}

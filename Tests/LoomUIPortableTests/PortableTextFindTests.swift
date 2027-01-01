#if LOOM_PORTABLE
import Foundation
import LoomCompiler
import LoomCore
@testable import LoomNavigation
@testable import LoomUI
import XCTest

final class PortableTextFindTests: XCTestCase {
    private static let glyph = CGSize(width: 10, height: 20)

    private final class Measurer: TextMeasurer {
        func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize {
            element.textLayout = element
            return CGSize(width: min(maxWidth, CGFloat(element.textRuns.string.utf16.count) * glyph.width), height: glyph.height)
        }

        func imageSize(_ element: Element) -> CGSize { .zero }
    }

    private final class Surface: TestSurface, LoomViewSurface {
        var revealed: Set<ObjectIdentifier> = []
        var projections: [LoomTheme] = []

        init(_ request: LoomViewSurfaceRequest) { super.init(request, measurer: Measurer(), visibleRowsOnly: true) }

        func report(to view: LoomRuntimeDelegate) { session.runtime.delegate = view }
        func revealsText(of element: Element) -> Bool { revealed.contains(ObjectIdentifier(element)) }
        func highlight(_ highlights: [LoomTextHighlight]) {}

        func textMeasurer(_ theme: LoomTheme) -> TextMeasurer? {
            projections.append(theme)
            return Measurer()
        }

        func placedText(_ element: Element, revealed: Bool, by measurer: TextMeasurer) -> LoomShownText? {
            guard let measurer = measurer as? Measurer, element.textLayout != nil else { return nil }
            let text = element.textRuns, shown = revealed ? [] : text.rich.spoilers
            let glyphs = (0..<text.string.utf16.count).filter { unit in !shown.contains { NSLocationInRange(unit, $0) } }.map { unit in
                LoomShownText.Glyph(range: NSRange(location: unit, length: 1), rect: CGRect(origin: CGPoint(x: CGFloat(unit) * glyph.width, y: 0), size: glyph), line: 0)
            }
            return LoomShownText(string: text.string, glyphs: glyphs)
        }
    }

    override func setUp() { LoomView.makeSurface = { Surface($0) } }
    override func tearDown() { LoomView.makeSurface = nil }

    private func view(_ source: String, height: CGFloat = 100) throws -> LoomView {
        LoomView(document: try LoomCompiler.compile(source, trust: .app), frame: CGRect(x: 0, y: 0, width: 360, height: height), trust: .app, startsSources: false)
    }

    private func surface(of view: LoomView) -> Surface { view.surface as! Surface }

    private static let rows = """
    state items = range(0, 100)
    state value = "old"
    ScrollView { List(spacing: 0) {
        for i in items key i {
            VStack(alignment: .leading) { Text("row \\(i) Needle \\(value)").id("row_\\(i)") }.frame(height: 32)
        }
    } }.id("scroll")
    """

    func testASpoilerIsFoundOnlyAfterItWasRevealed() throws {
        let view = try view("""
        ScrollView { List(spacing: 0) { for i in range(0, 3) key i {
            Text(spans: [["text": "before "], ["text": "secret", "spoiler": true]]).id("row_\\(i)")
        } } }
        """)
        let covered = view.renderedTextSnapshot()
        XCTAssertTrue(covered.matches("secret").isEmpty)
        surface(of: view).revealed = [ObjectIdentifier(try XCTUnwrap(view.element(id: "row_1")))]
        view.spoilersDidChange()
        XCTAssertFalse(view.isCurrent(covered))
        XCTAssertEqual(view.renderedTextSnapshot().matches("secret").count, 1)
    }

    func testSecretsAndHiddenTextsAreNotRead() throws {
        let view = try view("""
        VStack(alignment: .leading) {
            Text("needle shown")
            Text("needle hidden").hidden(true)
            Text("needle clear").opacity(0)
            Text("").secretText("needle")
            VStack(alignment: .leading) { Text("cut needle") }.frame(width: 70, height: 20).clip()
        }
        """)
        let snapshot = view.renderedTextSnapshot()
        XCTAssertTrue(snapshot.isComplete)
        XCTAssertEqual(snapshot.segments.map(\.text), ["needle shown", "cut nee"])
        XCTAssertTrue(view.isCurrent(snapshot))
        view.updateNow()
        XCTAssertFalse(view.isCurrent(snapshot))
    }

    func testAScrollInsideTheBuiltRowsEndsTheSnapshot() throws {
        let view = try view("ScrollView { VStack(alignment: .leading) { Text(\"needle\")  Rect().frame(width: 10, height: 400) } }.id(\"scroll\")")
        let snapshot = view.renderedTextSnapshot()
        view.advanceScrolling()
        XCTAssertTrue(view.isCurrent(snapshot))
        try XCTUnwrap(view.element(id: "scroll")).scrollOffset.y = 4
        view.advanceScrolling()
        XCTAssertFalse(view.isCurrent(snapshot))
    }

    func testASearchMeasuresWithItsOwnImages() throws {
        let view = try view(Self.rows)
        let picture = try XCTUnwrap(LoomBitmap.image([0, 0, 0, 255], width: 1, height: 1, bytesPerRow: 4, space: LoomRasterSpace.sRGB))
        XCTAssertNotNil(view.searchMeasurer(LoomTextFindProjection(image: { $0 == "own" ? picture : nil })))
        XCTAssertEqual(surface(of: view).projections.count, 1)
        XCTAssertTrue(surface(of: view).projections.allSatisfy { $0.images?("own") === picture && $0.images?("other") == nil })
    }

    func testAnOldSnapshotIsNotCurrentOnceTheStateChanges() throws {
        let view = try view("state value = \"old target\"\nVStack { Text(value) }"), snapshot = view.renderedTextSnapshot()
        XCTAssertEqual(snapshot.matches("target").count, 1)
        view.runtime.set("value", .string("new text"))
        XCTAssertTrue(view.hasPendingUpdate)
        XCTAssertFalse(view.isCurrent(snapshot))
        view.updateNow()
        XCTAssertTrue(view.renderedTextSnapshot().matches("target").isEmpty)
    }

    func testASurfaceWithoutTextGivesNoWholeResult() throws {
        LoomView.makeSurface = nil
        let view = try view(Self.rows)
        view.updateNow()
        XCTAssertFalse(view.hasPendingUpdate)
        XCTAssertFalse(view.renderedTextSnapshot().isComplete)
    }
}
#endif

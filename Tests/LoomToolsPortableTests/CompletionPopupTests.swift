import Foundation
@testable import LoomCompiler
import LoomCore
@testable import LoomTools
import XCTest

final class CompletionPopupTests: XCTestCase {
    func testCompletionFlipsOnlyWhenItWouldCrossTheBottomEdge() {
        let screen = CGRect(x: -1400, y: -60, width: 1400, height: 900)
        func origin(_ x: CGFloat, _ y: CGFloat) -> CGPoint {
            EditorPopupLayout.completion.frame(size: CGSize(width: 450, height: 88), anchor: CGRect(x: x, y: y, width: 1, height: 17),
                                               screen: screen, parent: .zero).origin
        }
        XCTAssertEqual(origin(-800, 300), CGPoint(x: -824, y: 209))
        XCTAssertEqual(origin(-1399, 31), CGPoint(x: -1400, y: -60))
        XCTAssertEqual(origin(-20, 30.5), CGPoint(x: -450, y: 50.5))
    }

    func testHelpPrefersAboveAndRespectsEachMeasurementLimit() {
        let screen = CGRect(x: 0, y: 0, width: 1200, height: 900)
        let anchor = CGRect(x: 960, y: 534, width: 1, height: 20)
        let doc = EditorPopupLayout.documentationSize(fittingHeight: 420)
        XCTAssertEqual(EditorPopupLayout.documentation.frame(size: doc, anchor: anchor, screen: screen, parent: .zero),
                       CGRect(x: 800, y: 560, width: 400, height: 340))
        XCTAssertEqual(EditorPopupLayout.documentation.frame(size: doc, anchor: anchor.offsetBy(dx: 0, dy: 1), screen: screen, parent: .zero).minY, 189)
        XCTAssertEqual(EditorPopupLayout.signatureWidth(measured: 15), 280)
        XCTAssertEqual(EditorPopupLayout.signatureWidth(measured: 333.5), 369.5)
        XCTAssertEqual(EditorPopupLayout.signatureWidth(measured: 560), 560)
        XCTAssertEqual(EditorPopupLayout.signatureSize(width: 280, fittingHeight: 12).height, 30)
        let signature = EditorPopupLayout.signatureSize(width: 560, fittingHeight: 123)
        XCTAssertEqual(EditorPopupLayout.signature.frame(size: signature, anchor: anchor, screen: screen, parent: .zero),
                       CGRect(x: 640, y: 558, width: 560, height: 92))
    }

    func testPanelsUseTheParentMarginsWhenThereIsNoScreen() {
        let parent = CGRect(x: 100, y: 100, width: 600, height: 300)
        let anchor = CGRect(x: 100, y: 95, width: 1, height: 20)
        let list = EditorPopupLayout.completion.frame(size: CGSize(width: 450, height: 88), anchor: anchor, screen: nil, parent: parent)
        XCTAssertEqual(list.origin, CGPoint(x: 84, y: 118))
        let doc = EditorPopupLayout.documentation.frame(size: CGSize(width: 400, height: 340), anchor: anchor, screen: nil, parent: parent)
        XCTAssertEqual(doc.origin, CGPoint(x: 100, y: 88))
    }

    func testCompletionSizeIncludesDetailsEvenForALaterRowAndShowsAtMostSevenRows() {
        let plain = LoomCompletionItem(label: "title", insert: "title", detail: "", kind: .field)
        let doc = LoomDocEntry(name: "Text", category: "Views", kind: .view, signature: "Text()", summary: "Render text")
        let view = LoomCompletionItem(label: "Text", insert: "Text()", detail: "", kind: .view, doc: doc)
        XCTAssertNil(CompletionList().row(from: -1, movingBy: 1))
        XCTAssertEqual(CompletionList(items: [plain]).size, CGSize(width: 450, height: 48))
        let items = CompletionList(items: [plain, view])
        XCTAssertEqual(items.size, CGSize(width: 811, height: 210))
        XCTAssertNil(items.item(at: -1))
        XCTAssertNil(items.item(at: 2))
        XCTAssertEqual(items.item(at: 1)?.doc, doc)
        XCTAssertEqual(items.row(from: 1, movingBy: -10), 0)
        XCTAssertEqual(items.row(from: 0, movingBy: 20), 1)
        XCTAssertEqual(items.row(from: 1, movingBy: .max), 1)
        XCTAssertEqual(items.row(from: -1, movingBy: .min), 0)
        let many = CompletionList(items: Array(repeating: plain, count: 8) + [view])
        XCTAssertEqual(many.size, CGSize(width: 811, height: 288))
        XCTAssertEqual(many.row(from: 7, movingBy: 1), 8)
    }

    func testCompletionAndBrowserKeepTheirOwnLabelsAndSharePermissionPrecedence() {
        let parameter = LoomParameterDoc(name: "size", type: "Int", defaultValue: "3")
        let doc = LoomDocEntry(name: "📐Size", category: "Geometry", kind: .component, signature: "full", parameters: [parameter],
                               returnType: "Rect", access: .app, permission: "draw", summary: "From the library")
        let item = LoomCompletionItem(label: doc.name, insert: "", detail: "Fallback", kind: .component, summary: "",
                                      access: .app, permission: "draw", doc: doc)
        let row = EditorEntryRow(item, partial: "📐s")
        XCTAssertEqual(row.title, .completion(matched: "📐S", remaining: "ize", suffix: "(size: Int = 3) -> Rect"))
        let modifier = LoomCompletionItem(label: "frame", insert: "", detail: "", kind: .modifier, doc: doc)
        XCTAssertEqual(EditorEntryRow(modifier, partial: "").title, .completion(matched: "", remaining: "frame", suffix: "(size: Int = 3)"))
        XCTAssertEqual(row.badge, "comp")
        XCTAssertEqual(row.summary, "Fallback")
        XCTAssertEqual(row.trustLabel, "draw")
        let browser = EditorEntryRow(doc)
        XCTAssertEqual(browser.title, .name(doc.name))
        XCTAssertEqual(browser.badge, "component")
        XCTAssertEqual(browser.summary, doc.summary)
        XCTAssertEqual(browser.trustLabel, "draw")
        XCTAssertEqual(doc.trustDisplay, "draw · app")
    }

    func testCanonicalPrefixKeepsTheOriginalSpellingAndTheNextCharacter() {
        for (name, partial) in [("É", "e\u{301}"), ("E\u{301}", "é")] {
            let item = LoomCompletionItem(label: name + "😀", insert: "", detail: "", kind: .field)
            let row = EditorEntryRow(item, partial: partial)
            guard case let .completion(matched, remaining, _) = row.title else { return XCTFail() }
            XCTAssertEqual(Array(matched.utf8), Array(name.utf8))
            XCTAssertEqual(remaining, "😀")
        }
    }

    func testCompactSignaturesAndAccessWithoutPermission() {
        let doc = LoomDocEntry(name: "value", category: "", kind: .field, signature: "", returnType: "String", summary: "")
        func row(_ kind: LoomCompletionItem.Kind, access: LoomAccess = .public) -> EditorEntryRow {
            EditorEntryRow(LoomCompletionItem(label: "value", insert: "", detail: "", kind: kind, access: access, permission: "", doc: doc),
                           partial: "different")
        }
        XCTAssertEqual(row(.field).title, .completion(matched: "", remaining: "value", suffix: ": String"))
        XCTAssertEqual(row(.function).title, .completion(matched: "", remaining: "value", suffix: "() -> String"))
        XCTAssertEqual(row(.modifier).title, .completion(matched: "", remaining: "value", suffix: ""))
        XCTAssertNil(row(.field).trustLabel)
        XCTAssertEqual(row(.field, access: .user).trustLabel, "user")
    }

    func testSignatureHelpFallsBackWhenNoActiveParameterIsDocumented() {
        let parameters = [LoomParameterDoc(name: "first"), LoomParameterDoc(name: "second", summary: "Second")]
        func summary(_ active: Int) -> String {
            LoomSignatureHelp(name: "value", signature: "", parameters: parameters, activeParameter: active, summary: "All", doc: nil).popupSummary
        }
        XCTAssertEqual(summary(-1), "All")
        XCTAssertEqual(summary(0), "All")
        XCTAssertEqual(summary(1), "Second")
        XCTAssertEqual(summary(2), "All")
    }
}

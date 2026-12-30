@testable import LoomUI
import XCTest

final class DocumentModalResizeTests: XCTestCase {
    private let old = CGSize(width: 300, height: 200), new = CGSize(width: 320, height: 260)

    func testANewPageLaysTheContentOutFromItsOrigin() {
        let relayout = LoomDocumentModal.Relayout(from: old, to: new, contentSize: self.new, resizing: false, duration: 0.2, morphOpening: true)
        XCTAssertEqual(relayout?.frame, CGRect(x: 0, y: 0, width: 320, height: 260))
        XCTAssertEqual(relayout?.duration, 0.2)
        XCTAssertEqual(relayout?.retargetsMorph, true)
        XCTAssertEqual(LoomDocumentModal.Relayout(from: old, to: new, contentSize: self.new, resizing: false, duration: nil, morphOpening: false)?.retargetsMorph, false)
    }

    func testAnUnchangedPageIsLaidOutOnlyForAResizeThatTheContentDoesNotFollow() {
        XCTAssertNil(LoomDocumentModal.Relayout(from: old, to: old, contentSize: self.new, resizing: false, duration: nil, morphOpening: true))
        XCTAssertNil(LoomDocumentModal.Relayout(from: old, to: old, contentSize: self.old, resizing: true, duration: nil, morphOpening: true))
        XCTAssertEqual(LoomDocumentModal.Relayout(from: old, to: old, contentSize: self.new, resizing: true, duration: nil, morphOpening: false)?.frame.size, old)
    }

    func testContentKeepsItsSizeWhileThePageIsNotMeasuredYet() {
        XCTAssertNil(LoomDocumentModal.Relayout(from: .zero, to: .zero, contentSize: self.new, resizing: true, duration: nil, morphOpening: false))
        XCTAssertEqual(LoomDocumentModal.Relayout(from: .zero, to: new, contentSize: self.new, resizing: true, duration: nil, morphOpening: false)?.frame.size, new)
    }
}

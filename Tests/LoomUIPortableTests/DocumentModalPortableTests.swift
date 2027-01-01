import XCTest
import LoomCore
@testable import LoomUI

final class DocumentModalPortableTests: XCTestCase {
    private typealias Modal = LoomDocumentModal

    func testRequestedSizeKeepsBothDimensions() {
        XCTAssertEqual(Modal.requested(CGSize(width: 200, height: 120)), .list([.double(200), .double(120)]))
    }

    func testBackdropTargetsUseInstalledDuration() {
        Modal.installLayoutTokens(["modalDismiss": 375])
        defer { Modal.installLayoutTokens([:]) }
        XCTAssertEqual(Modal.metrics["dismiss"]?.asDouble, 0.375)
        XCTAssertEqual([false, true].map { Modal.dimDuration(closing: $0, animated: true) }, [.double(0.15), .double(0.375)])
        XCTAssertEqual(Modal.dimDuration(closing: true, animated: false), .int(0))
        let flight = Modal.flight(CGRect(x: 1, y: 2, width: 60, height: 40), CGRect(x: 0, y: 0, width: 30, height: 20))
        XCTAssertEqual(flight.first?.asList?.count, 3)
    }
}

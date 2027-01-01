import XCTest
import LoomCore
import LoomGeometry
@testable import LoomUI

final class DropPlanTests: XCTestCase {
    func testContentsKeepTheirFilesAndSetTheirKinds() {
        let modern = LoomDropContents(files: ["/tmp/a.png"], hasImage: true, text: "hello", board: "drag")
        XCTAssertEqual(modern.files, ["/tmp/a.png"])
        XCTAssertEqual(modern.text, "hello")
        XCTAssertEqual(modern.board, "drag")
        XCTAssertEqual(modern.kinds, DropKinds.files | DropKinds.image | DropKinds.text)

        let plain = LoomDropContents(files: ["/tmp/legacy.txt"], hasImage: false, text: nil, board: "drag")
        XCTAssertEqual(plain.files, ["/tmp/legacy.txt"])
        XCTAssertEqual(plain.text, "")
        XCTAssertEqual(plain.kinds, DropKinds.files)
    }

    func testTheShieldCoversEveryDropTargetInsideTheView() {
        let bounds = CGRect(x: 0, y: 0, width: 100, height: 80)
        var shield = LoomDropShieldPlan()
        XCTAssertNil(shield.area(in: bounds))
        shield.cover(CGRect(x: -10, y: 20, width: 50, height: 40), kinds: DropKinds.files)
        XCTAssertEqual(shield.area(in: bounds), CGRect(x: 0, y: 20, width: 40, height: 40))
        XCTAssertEqual(shield.kinds, DropKinds.files)
        shield.cover(CGRect(x: 60, y: 10, width: 10, height: 10), kinds: DropKinds.text)
        XCTAssertEqual(shield.area(in: bounds), CGRect(x: 0, y: 10, width: 70, height: 50))
        XCTAssertEqual(shield.kinds, DropKinds.files | DropKinds.text)
    }

    func testThereIsNoShieldForTargetsOutsideTheViewOrWithoutASize() {
        let bounds = CGRect(x: 0, y: 0, width: 100, height: 80)
        var outside = LoomDropShieldPlan()
        outside.cover(CGRect(x: 200, y: 0, width: 20, height: 20), kinds: DropKinds.files)
        XCTAssertNil(outside.area(in: bounds))
        var beside = LoomDropShieldPlan()
        beside.cover(CGRect(x: 100, y: 0, width: 20, height: 20), kinds: DropKinds.files)
        XCTAssertNil(beside.area(in: bounds))
        var flat = LoomDropShieldPlan()
        flat.cover(CGRect(x: 10, y: 10, width: 0, height: 20), kinds: DropKinds.files)
        XCTAssertNil(flat.area(in: bounds))
    }
}

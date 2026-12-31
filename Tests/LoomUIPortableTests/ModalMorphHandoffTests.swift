import LoomApp
@testable import LoomUI
import XCTest

final class ModalMorphHandoffTests: XCTestCase {
    private typealias Context = LoomModalMorphContext

    func testOldTimerCannotExpireNewSnapshot() throws {
        defer { Context.clear() }
        let rect = CGRect(x: 12, y: 4, width: -3, height: -1)
        let old = Context.store(.init(image: try image(), screenRect: .zero), at: 0)
        let next = try image()
        _ = Context.store(.init(image: next, screenRect: rect), at: 0.3)
        old()
        let snapshot = try XCTUnwrap(Context.consumeSnapshot(at: 0.45))
        XCTAssertTrue(snapshot.image === next)
        XCTAssertEqual(snapshot.screenRect.origin.x, 12)
        XCTAssertEqual(snapshot.screenRect.size.width, -3)
        XCTAssertNil(Context.consumeSnapshot(at: 0.45))
        var picture: LoomPixelImage? = try image()
        weak var retained = picture
        let expire = Context.store(.init(image: try XCTUnwrap(picture), screenRect: rect), at: 0)
        picture = nil
        XCTAssertNotNil(retained)
        expire()
        XCTAssertNil(retained)
        _ = Context.store(.init(image: next, screenRect: rect), at: 0.3)
        Context.clear()
        XCTAssertNil(Context.consumeSnapshot(at: 0.45))
    }

    func testRejectedSnapshotsReleaseTheirPictures() throws {
        defer { Context.clear() }
        for (width, age) in [(0.99, 0.0), (1.0, 0.4)] {
            var picture: LoomPixelImage? = try image()
            weak var retained = picture
            let rect = CGRect(x: 0, y: 0, width: width, height: 1)
            _ = Context.store(.init(image: try XCTUnwrap(picture), screenRect: rect), at: 0)
            picture = nil
            XCTAssertNotNil(retained)
            XCTAssertNil(Context.consumeSnapshot(at: age))
            XCTAssertNil(retained)
        }
    }

    func testExpiredOwnerIsNotInspectedAndSmallOwnersAreRejected() throws {
        let window = modalTestWindow(), root = try XCTUnwrap(window.contentView)
        let owner = LoomPresentationHost(frame: root.bounds)
        root.addSubview(owner)
        Context.registerOwner(owner)
        XCTAssertNil(Context.consumeOwner(at: Context.ownerTime + 60) { _ in
            XCTFail("Expired owner queried")
            return owner.bounds
        })
        for size in [CGSize(width: 0.99, height: 1), CGSize(width: 1, height: 0.99)] {
            owner.frame.size = size
            Context.registerOwner(owner)
            XCTAssertNil(Context.consumeOwner())
        }
        XCTAssertTrue(owner.window === window)
    }

    func testOwnerIsWeakAndDetachedOwnersAreConsumed() throws {
        let window = modalTestWindow(), root = try XCTUnwrap(window.contentView)
        let owner = LoomPresentationHost(frame: root.bounds)
        Context.registerOwner(owner)
        XCTAssertNil(Context.consumeOwner())
        root.addSubview(owner)
        XCTAssertNil(Context.consumeOwner())
        var temporary: LoomPresentationHost? = LoomPresentationHost(frame: owner.bounds)
        weak var removed = temporary
        if let temporary { Context.registerOwner(temporary) }
        temporary = nil
        XCTAssertNil(removed)
        let replacement = LoomPresentationHost(frame: root.bounds)
        root.addSubview(replacement)
        Context.registerOwner(owner)
        Context.registerOwner(replacement)
        Context.clearOwner(owner)
        XCTAssertTrue(Context.consumeOwner() === replacement)
        XCTAssertTrue(owner.window === window)
    }
}

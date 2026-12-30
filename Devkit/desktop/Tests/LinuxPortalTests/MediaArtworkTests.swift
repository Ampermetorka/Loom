import Foundation
import PlatformServices
import XCTest
@testable import LinuxPortal

final class MediaArtworkTests: XCTestCase {
    func testArtworkIsReadOnceForTheSameImage() {
        let bus = HostMediaBus()
        let storage = TestStorage(Data(count: 4))
        let image = PlatformImage(width: 1, height: 1, storage: storage)
        XCTAssertTrue(bus.picture(of: image).fresh)
        XCTAssertFalse(bus.picture(of: image).fresh)
        XCTAssertEqual(storage.reads, 1)
        XCTAssertTrue(bus.picture(of: nil).fresh)
        XCTAssertFalse(bus.picture(of: nil).fresh)
    }

    func testImpossibleDimensionsAreRejectedBeforeAccessingPixels() {
        let bus = HostMediaBus()
        let storage = TestStorage(Data())
        for (width, height) in [(0, 1), (1, -1), (Int.max, Int.max), (4097, 1), (4096, 1025)] {
            XCTAssertEqual(bus.picture(of: PlatformImage(width: width, height: height, storage: storage)).pixels, [])
        }
        XCTAssertEqual(storage.reads, 0)
    }

    func testMalformedStorageDoesNotReachTheResizer() {
        let bus = HostMediaBus()
        for bytes in [nil, Data(count: 4), Data(count: 513 * 4 + 1)] {
            let storage = TestStorage(bytes)
            XCTAssertEqual(bus.picture(of: PlatformImage(width: 513, height: 1, storage: storage)).pixels, [])
            XCTAssertEqual(storage.reads, 1)
            XCTAssertEqual(storage.resizes, 0)
        }
    }

    func testSlicedPixelsPassDirectlyAndResizeWithBoundedDimensions() {
        let bus = HostMediaBus()
        let bytes = Data([0, 255, 0, 0, 255, 0])[1..<5]
        XCTAssertEqual(bus.picture(of: PlatformImage(width: 1, height: 1, storage: TestStorage(bytes))).pixels, [255, 0, 0, 255])

        let largeBytes = Data(count: 513 * 5 * 4 + 2)
        let large = bus.picture(of: PlatformImage(width: 513, height: 5, storage: TestStorage(largeBytes[1..<(largeBytes.count - 1)])))
        XCTAssertEqual([large.width, large.height], [512, 5])
        XCTAssertEqual(large.pixels.count, 512 * 5 * 4)
    }
}

private final class TestStorage: PlatformImageStorage {
    private let bytes: Data?
    private(set) var reads = 0
    private(set) var resizes = 0

    init(_ bytes: Data?) { self.bytes = bytes }

    func pixels() -> PlatformPixels? {
        reads += 1
        return bytes.map { PlatformPixels(premultipliedRGBA: $0) }
    }

    func pixels(width: Int, height: Int, colorSpace: PlatformColorSpace?) -> PlatformPixels? {
        resizes += 1
        return nil
    }
}

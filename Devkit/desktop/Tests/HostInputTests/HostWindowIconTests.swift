#if os(Linux) || os(Windows)
import Foundation
import HostInput
import PlatformServices
import XCTest

final class HostWindowIconTests: XCTestCase {
    private final class Icon: PlatformApplicationIcon {
        let size = CGSize(width: 2, height: 1)
        var asked: [CGSize] = []

        func bitmap(pixelSize: CGSize) -> PlatformImage? {
            asked.append(pixelSize)
            return PlatformImage(width: 2, height: 1, pixels: PlatformPixels(premultipliedRGBA: Data([1, 2, 3, 4, 5, 6, 7, 8])))
        }
    }

    func testWithoutAChosenIconTheWindowShowsTheProgramsOwn() {
        let own = Icon(), chosen = Icon()
        HostWindowIcon.fallback = own
        HostWindowIcon.show(nil)
        HostWindowIcon.show(chosen)
        XCTAssertEqual([own.asked, chosen.asked], [[own.size], [chosen.size]])
        HostWindowIcon.fallback = nil
        HostWindowIcon.show(nil)
        XCTAssertEqual(own.asked.count, 1)
    }
}
#endif

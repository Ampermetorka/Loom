#if os(Linux) || os(Windows)
import CLoomHost
@testable import HostInput
import PlatformServices
import XCTest

final class CameraFramesTests: XCTestCase {
    private let planes = Array(UInt8(1) ... 12)
    private var id: UInt32 = 0
    private var events: [PlatformCameraEvent] = []

    private func open() -> PlatformObservation { CameraFrames.observe({ [unowned self] in events.append($0) }) { id = $0 } }

    private func show(_ id: UInt32) {
        let frame = LoomCameraFrame(width: 4, height: 2, turn: 3, bt601: true, full: true, time: 10)
        planes.withUnsafeBufferPointer { CameraFrames.frame(id, frame, LoomVideoPixels(ptr: $0.baseAddress!, len: $0.count)) }
    }

    func testAFrameArrivesUntilTheStreamIsCancelled() throws {
        let look = PlatformVideoFrame.Look(matrix: .bt601, isFullRange: true, turn: .threeQuarters)
        let picture = try XCTUnwrap(PlatformVideoFrame(width: 4, height: 2, look: look, planes: planes))
        let stream = open()
        show(id)
        stream.cancel()
        show(id)
        CameraFrames.finish(id, 1)
        XCTAssertEqual(events, [.frame(picture, timestampNanoseconds: 10)])
    }

    func testAFailureArrivesOnceWithItsCauseAndNotInTheNextStream() {
        for (code, cause) in [(UInt32(1), PlatformCameraFailure.permissionDenied), (2, .deviceRemoved), (3, .unavailable)] {
            events = []
            let ended = open(), old = id, next = open()
            XCTAssertNotEqual(id, old)
            for _ in 0 ..< 2 { CameraFrames.finish(old, code) }
            show(old)
            XCTAssertEqual(events, [.failed(cause)])
            ended.cancel()
            next.cancel()
        }
    }
}
#endif

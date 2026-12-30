#if os(Linux) || os(Windows)
import CLoomHost
import PlatformServices

package enum CameraFrames {
    private static let streams = HostReplies<PlatformCameraEvent>()

    package static func observe(_ handler: @escaping (PlatformCameraEvent) -> Void, begin: (UInt32) -> Void) -> PlatformObservation {
        let id = streams.add(handler)
        begin(id)
        return PlatformBlockObservation {
            streams.remove(id)
            loom_camera_stop(id)
        }
    }

    package static let frame: @convention(c) (UInt32, LoomCameraFrame, LoomVideoPixels) -> Void = { id, frame, planes in
        let look = PlatformVideoFrame.Look(matrix: frame.bt601 ? .bt601 : .bt709, isFullRange: frame.full, turn: PlatformVideoFrame.Turn(rawValue: frame.turn) ?? .none)
        let planes = Array(UnsafeBufferPointer(start: planes.ptr, count: planes.len))
        guard let picture = PlatformVideoFrame(width: Int(frame.width), height: Int(frame.height), look: look, planes: planes) else { return }
        streams.send(id, .frame(picture, timestampNanoseconds: frame.time))
    }

    package static let finish: @convention(c) (UInt32, UInt32) -> Void = { id, failure in
        streams.answer(id, .failed(failure == 1 ? .permissionDenied : failure == 2 ? .deviceRemoved : .unavailable))
    }
}
#endif

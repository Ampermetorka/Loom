import Foundation
import LoomAudioPayload
import XCTest
@testable import LinuxPortal

final class HostSoundsTests: XCTestCase {
    private final class Recorder {
        private let lock = NSLock()
        private var nextID: UInt32 = 0
        var opened: [Float] = []
        var started: [(UInt32, [UInt8], Int32)] = []
        var volumeCalls: [(UInt32, Float)] = []
        var stopped: [UInt32] = []
        var copies = 0
        var queued: [() -> Void] = []

        func calls(
            onOpen: ((UInt32) -> Void)? = nil,
            onCopy: (() -> Void)? = nil
        ) -> HostSound.Calls {
            HostSound.Calls(
                open: { volume in
                    let id = self.lock.withLock {
                        self.nextID += 1
                        self.opened.append(volume)
                        return self.nextID
                    }
                    onOpen?(id)
                    return id
                },
                start: { id, bytes, repeats in
                    self.lock.withLock { self.started.append((id, bytes, repeats)) }
                },
                setVolume: { id, volume in
                    self.lock.withLock { self.volumeCalls.append((id, volume)) }
                },
                stop: { id in
                    self.lock.withLock { self.stopped.append(id) }
                },
                copyBytes: { data in
                    self.lock.withLock { self.copies += 1 }
                    onCopy?()
                    return [UInt8](data)
                },
                dispatch: { work in
                    self.lock.withLock { self.queued.append(work) }
                }
            )
        }

        func queuedWork() -> [() -> Void] {
            lock.withLock { queued }
        }

        func drain() {
            while let work = lock.withLock({ queued.isEmpty ? nil : queued.removeFirst() }) {
                work()
            }
        }

        func snapshot() -> (opened: [Float], started: [(UInt32, [UInt8], Int32)], volumeCalls: [(UInt32, Float)], stopped: [UInt32], copies: Int, queuedCount: Int) {
            lock.withLock { (opened, started, volumeCalls, stopped, copies, queued.count) }
        }
    }

    func testPlayThenStopSkipsDecodingAndStarting() {
        let recorder = Recorder()
        let sound = HostSound(Data([1, 2, 3]), calls: recorder.calls())
        XCTAssertTrue(sound.play())
        XCTAssertTrue(sound.stop())
        XCTAssertFalse(sound.stop())
        recorder.drain()
        let state = recorder.snapshot()
        XCTAssertEqual(state.opened, [1])
        XCTAssertEqual(state.stopped, [1])
        XCTAssertEqual(state.copies, 0)
        XCTAssertTrue(state.started.isEmpty)
    }

    func testStopDuringCopySkipsStarting() {
        let recorder = Recorder()
        var sound: HostSound?
        sound = HostSound(Data([1, 2, 3]), calls: recorder.calls(onCopy: {
            sound?.stop()
        }))
        XCTAssertTrue(sound?.play() == true)
        recorder.drain()
        let state = recorder.snapshot()
        XCTAssertEqual(state.copies, 1)
        XCTAssertEqual(state.stopped, [1])
        XCTAssertTrue(state.started.isEmpty)
    }

    func testSecondPlaySkipsStaleDecodeAndStartsLatestID() {
        let recorder = Recorder()
        let sound = HostSound(Data([4, 5]), repeats: 2, calls: recorder.calls())
        XCTAssertTrue(sound.play())
        XCTAssertTrue(sound.play())
        let queued = recorder.queuedWork()
        XCTAssertEqual(queued.count, 2)
        queued[0]()
        var state = recorder.snapshot()
        XCTAssertEqual(state.stopped, [1])
        XCTAssertEqual(state.copies, 0)
        XCTAssertTrue(state.started.isEmpty)
        queued[1]()
        state = recorder.snapshot()
        XCTAssertEqual(state.copies, 1)
        XCTAssertEqual(state.started.count, 1)
        XCTAssertEqual(state.started[0].0, 2)
        XCTAssertEqual(state.started[0].1, [4, 5])
        XCTAssertEqual(state.started[0].2, 2)
    }

    func testVolumeUpdatesUseLockedIDAndSkipZeroID() {
        let recorder = Recorder()
        let sound = HostSound(Data([1, 2]), calls: recorder.calls())
        sound.volume = 0.25
        XCTAssertEqual(sound.volume, 0.25)
        XCTAssertTrue(recorder.snapshot().volumeCalls.isEmpty)
        XCTAssertTrue(sound.play())
        sound.volume = 0.75
        XCTAssertTrue(sound.stop())
        sound.volume = 0.5
        let state = recorder.snapshot()
        XCTAssertEqual(state.opened, [0.25])
        XCTAssertEqual(state.volumeCalls.count, 1)
        XCTAssertEqual(state.volumeCalls[0].0, 1)
        XCTAssertEqual(state.volumeCalls[0].1, 0.75)
    }

    func testStopDuringOpenStopsOpenedIDAndSkipsDispatch() {
        let recorder = Recorder()
        var sound: HostSound?
        sound = HostSound(Data([1, 2]), calls: recorder.calls(onOpen: { _ in
            sound?.stop()
        }))
        XCTAssertFalse(sound?.play() == true)
        let state = recorder.snapshot()
        XCTAssertEqual(state.opened, [1])
        XCTAssertEqual(state.stopped, [1])
        XCTAssertEqual(state.queuedCount, 0)
    }

    func testVolumeChangedDuringOpenAppliesLatestVolume() {
        let recorder = Recorder()
        var sound: HostSound?
        sound = HostSound(Data([1, 2]), calls: recorder.calls(onOpen: { _ in
            sound?.volume = 0.25
        }))
        XCTAssertTrue(sound?.play() == true)
        let state = recorder.snapshot()
        XCTAssertEqual(state.opened, [1])
        XCTAssertEqual(state.volumeCalls.count, 1)
        XCTAssertEqual(state.volumeCalls[0].0, 1)
        XCTAssertEqual(state.volumeCalls[0].1, 0.25)
    }

    func testConcurrentPlayStopAndVolumeStayConsistent() {
        race(asyncStart: false)
    }

    func testConcurrentAsyncDecodeWithPlayStopAndVolumeDoesNotLeakOrDeadlock() {
        race(asyncStart: true)
    }

    private func race(asyncStart: Bool) {
        let recorder = Recorder()
        let queue = DispatchQueue(label: "host-sound-race", attributes: .concurrent)
        let starts = DispatchGroup()
        var calls = recorder.calls()
        if asyncStart {
            calls.dispatch = { work in queue.async(group: starts, execute: work) }
        }
        let sound = HostSound(Data([1, 2, 3]), calls: calls)
        let group = DispatchGroup()
        for index in 0..<200 {
            queue.async(group: group) {
                switch index % 3 {
                case 0:
                    _ = sound.play()
                case 1:
                    _ = sound.stop()
                default:
                    sound.volume = Float(index % 10) / 10
                    _ = sound.volume
                }
            }
        }
        group.wait()
        _ = sound.stop()
        starts.wait()
        recorder.drain()
        let state = recorder.snapshot()
        XCTAssertTrue(state.volumeCalls.allSatisfy { $0.0 != 0 })
        XCTAssertTrue(state.stopped.allSatisfy { $0 != 0 })
        XCTAssertEqual(Set(state.stopped).count, state.stopped.count)
        XCTAssertEqual(Set(state.stopped), Set(state.opened.indices.map { UInt32($0 + 1) }))
        if asyncStart {
            XCTAssertTrue(Set(state.started.map { $0.0 }).isSubset(of: Set(state.stopped)))
        } else {
            XCTAssertTrue(state.started.isEmpty)
        }
    }

    func testWaveEncodesNaNAsSilenceInWholeNumberPCM() {
        let samples: [Float] = [.nan, -.nan, .signalingNaN, -.infinity, -1, 0, 1, .infinity]
        let sound = LoomAudioPayload(sampleRate: 8000, channels: 1, frames: samples.count, samples: samples)
        let bytes = HostSounds.wave(sound, wholeNumbers: true)
        let pcm = stride(from: 44, to: bytes.count, by: 2).map { index in
            Int16(bitPattern: UInt16(bytes[index]) | (UInt16(bytes[index + 1]) << 8))
        }
        XCTAssertEqual(pcm, [0, 0, 0, -32767, -32767, 0, 32767, 32767])
    }
}

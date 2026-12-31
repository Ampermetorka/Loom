#if os(Windows) && LOOM_PLATFORM_SERVICES
import Foundation
import HostInput
import PlatformServices
import WinSDK
import XCTest
@testable import WindowsClipboard

final class MediaControlsTests: XCTestCase {
    func testThePlatformInstallsTheMediaControls() {
        let saved = Platform.current
        defer { Platform.install(saved) }
        WindowsPlatform.install()
        XCTAssertTrue(Platform.current.mediaControls === HostMediaControls.connect(deliver: WindowsPlatform.onMain))
    }

    func testMediaKeysReachTheHandlers() throws {
        try XCTSkipUnless(ProcessInfo.processInfo.environment["LOOM_MEDIA_SMOKE"] == "1")
        let controls = try XCTUnwrap(HostMediaControls.connect(deliver: WindowsPlatform.onMain))
        var commands: [PlatformMediaCommand] = []
        let observation = controls.observeCommands {
            XCTAssertTrue(Thread.isMainThread)
            commands.append($0)
            return true
        }
        defer {
            observation.cancel()
            controls.publish(nil)
        }
        func press(_ key: Int32, until command: PlatformMediaCommand) {
            RunLoop.main.run(until: Date().addingTimeInterval(0.5))
            commands = []
            for _ in 0..<20 where !commands.contains(command) {
                keybd_event(BYTE(key), 0, DWORD(KEYEVENTF_EXTENDEDKEY), 0)
                keybd_event(BYTE(key), 0, DWORD(KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP), 0)
                RunLoop.main.run(until: Date().addingTimeInterval(0.25))
            }
            print("media smoke: \(command): \(commands)")
            XCTAssertEqual(commands.first, command)
        }

        controls.setAvailable([.nextTrack, .previousTrack])
        controls.publish(track(.playing))
        press(VK_MEDIA_PLAY_PAUSE, until: .pause)
        controls.publish(track(.paused))
        press(VK_MEDIA_PLAY_PAUSE, until: .play)
        press(VK_MEDIA_NEXT_TRACK, until: .nextTrack)
        press(VK_MEDIA_PREV_TRACK, until: .previousTrack)
    }

    private func track(_ state: PlatformNowPlaying.State) -> PlatformNowPlaying {
        PlatformNowPlaying(title: "Loom Проверка", artist: "Артист", kind: .audio, state: state, duration: 180, elapsed: 10, rate: 1)
    }
}
#endif

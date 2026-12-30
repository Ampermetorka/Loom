import Foundation
import PlatformLinux
import PlatformServices
import XCTest
@testable import LinuxPortal

final class SoundTests: XCTestCase {
    private let folder = FileManager.default.temporaryDirectory.appendingPathComponent("loom-sounds-\(UUID().uuidString)")

    override func setUpWithError() throws { try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true) }
    override func tearDownWithError() throws { try FileManager.default.removeItem(at: folder) }

    func testThePlatformPlaysAndStopsASound() throws {
        let idle = LinuxIdleTime(isWaylandSession: false, mutter: { nil }, screenSaver: { nil })
        let sounds = LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: idle, sounds: HostSounds(folders: [])).sounds
        let file = folder.appendingPathComponent("Звук.wav")
        try silence.write(to: file)
        let sound = try XCTUnwrap(sounds.sound(contentsOf: file, byReference: false))
        try FileManager.default.removeItem(at: file)
        sound.volume = 0
        XCTAssertFalse(sound.stop())
        XCTAssertTrue(sound.play())
        XCTAssertTrue(sound.play())
        XCTAssertTrue(sound.stop())
        XCTAssertFalse(sound.stop())
    }

    func testThePlatformRepeatsASoundUntilItIsStopped() throws {
        let idle = LinuxIdleTime(isWaylandSession: false, mutter: { nil }, screenSaver: { nil })
        let sounds = LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: idle, sounds: HostSounds(folders: [])).sounds
        let fixtures = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../media/fixtures").standardizedFileURL
        let file = folder.appendingPathComponent("ring.wav")
        try silence.write(to: file)
        XCTAssertNil(sounds.repeatingSound(contentsOf: folder.appendingPathComponent("missing.wav"), repeats: -1))
        for url in [file] + ["tone.caf", "tone.m4a", "tone.mp3"].map({ fixtures.appendingPathComponent($0) }) {
            for repeats in [Int.min, -1, 0, 3, .max] {
                let sound = try XCTUnwrap(sounds.repeatingSound(contentsOf: url, repeats: repeats), "\(url.lastPathComponent) \(repeats)")
                sound.volume = 0
                XCTAssertTrue(sound.play())
                XCTAssertTrue(sound.stop())
                XCTAssertFalse(sound.stop())
            }
        }
    }

    func testRepeatingSoundsNeedAFileWithData() throws {
        let file = folder.appendingPathComponent("ring.wav"), sounds = HostSounds(folders: [])
        XCTAssertNil(sounds.makeRepeatingSound(fileURL: file, repeats: -1))
        XCTAssertNil(sounds.makeRepeatingSound(fileURL: folder, repeats: -1))
        try Data().write(to: file)
        XCTAssertNil(sounds.makeRepeatingSound(fileURL: file, repeats: -1))
        try Data(count: LinuxFeedback.defaultMaxSoundDataBytes + 1).write(to: file)
        XCTAssertNil(sounds.makeRepeatingSound(fileURL: file, repeats: -1))
        try silence.write(to: file)
        XCTAssertNotNil(sounds.makeRepeatingSound(fileURL: file, repeats: -1))
    }

    func testNamesComeFromTheTheme() throws {
        let theme = folder.appendingPathComponent("sounds/freedesktop/stereo"), sounds = HostSounds(folders: [folder.path])
        try FileManager.default.createDirectory(at: theme, withIntermediateDirectories: true)
        for file in ["complete.oga", "message-new.ogg", "camera.disabled"] { try silence.write(to: theme.appendingPathComponent(file)) }
        for name in ["complete", "Glass", "message-new-instant"] { XCTAssertNotNil(sounds.makeSound(named: name), name) }
        for name in ["", "missing", "camera"] { XCTAssertNil(sounds.makeSound(named: name), name) }
    }

    func testConcurrentPlayStopAndVolumeStayConsistent() throws {
        let sound = try XCTUnwrap(HostSounds(folders: []).makeSound(data: silence))
        sound.volume = 0
        DispatchQueue.concurrentPerform(iterations: 200) { index in
            switch index % 3 {
            case 0: _ = sound.play()
            case 1: _ = sound.stop()
            default: sound.volume = 0
            }
        }
        _ = sound.stop()
        XCTAssertFalse(sound.stop())
    }

    func testMissingEmptyAndOversizedFilesMakeNoSound() throws {
        let sounds = HostSounds(folders: [])
        let file = folder.appendingPathComponent("file.wav")
        XCTAssertNil(sounds.makeSound(fileURL: file, byReference: true))
        XCTAssertNil(sounds.makeSound(fileURL: folder, byReference: true))
        try Data().write(to: file)
        XCTAssertNil(sounds.makeSound(fileURL: file, byReference: true))
        var bytes = Data(count: LinuxFeedback.defaultMaxSoundDataBytes)
        XCTAssertNotNil(sounds.makeSound(data: bytes))
        try bytes.write(to: file)
        XCTAssertNotNil(sounds.makeSound(fileURL: file, byReference: true))
        bytes.append(0)
        XCTAssertNil(sounds.makeSound(data: bytes))
        try bytes.write(to: file)
        XCTAssertNil(sounds.makeSound(fileURL: file, byReference: true))
    }

    func testTheThemeSoundsOnTheDevice() throws {
        try XCTSkipUnless(ProcessInfo.processInfo.environment["LOOM_SOUND_SMOKE"] == "1")
        LinuxPlatform.install()
        let sounds = Platform.current.sounds
        XCTAssertTrue(sounds.isAudible(.system))
        sounds.beep()
        Thread.sleep(forTimeInterval: 1.5)
        XCTAssertTrue(try XCTUnwrap(sounds.sound(named: "Glass")).play())
        Thread.sleep(forTimeInterval: 2.5)
    }

    private var silence: Data {
        var wave = Data("RIFF".utf8) + [68, 1, 0, 0] + Data("WAVEfmt ".utf8) + [16, 0, 0, 0, 1, 0, 1, 0, 0xC0, 0x5D, 0, 0, 0x80, 0xBB, 0, 0, 2, 0, 16, 0]
        wave += Data("data".utf8) + [32, 1, 0, 0] + Data(count: 288)
        return wave
    }
}

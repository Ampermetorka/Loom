import Foundation
import LoomAudioPayload
import PlatformLinux
import PlatformServices
import XCTest
@testable import LinuxPortal

final class SoundTests: XCTestCase {
    private let folder = FileManager.default.temporaryDirectory.appendingPathComponent("loom-sounds-\(UUID().uuidString)")

    override func setUpWithError() throws { try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true) }
    override func tearDownWithError() throws { try FileManager.default.removeItem(at: folder) }

    private func theme(_ name: String, _ files: [String]) throws -> URL {
        let theme = folder.appendingPathComponent(name)
        try FileManager.default.createDirectory(at: theme, withIntermediateDirectories: true)
        for file in files { try silence.write(to: theme.appendingPathComponent(file)) }
        return theme
    }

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

    func testPlaybackForwardsOriginalFilesToTheMixer() throws {
        let fixtures = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../media/fixtures").standardizedFileURL
        for name in ["tone.mp3", "tone.flac", "tone.m4a", "tone.aac", "tone.caf", "tone.ogg"] {
            let file = try Data(contentsOf: fixtures.appendingPathComponent(name))
            var starts = 0
            let calls = HostSound.Calls(open: { _ in 1 }, start: { _, bytes, _ in
                starts += 1
                XCTAssertEqual(Data(bytes), file, name)
            }, dispatch: { $0() })
            XCTAssertTrue(HostSound(file, calls: calls).play())
            XCTAssertEqual(starts, 1, name)
        }
        let stereo = LoomAudioPayload(sampleRate: 11025, channels: 2, frames: 3, samples: [0.5, -1, 0, 0.25, 2, -0.125])
        XCTAssertEqual(try LoomAudioPayload.decodeWave(Data(HostSounds.wave(stereo)), limits: .plugin), stereo)
    }

    func testANotificationServerGetsATonesFileThatItCanPlay() throws {
        let fixtures = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../media/fixtures").standardizedFileURL
        let tones = NotificationTones(folder: folder.appendingPathComponent("cache/tones")), limits = LoomAudioLimits.plugin
        for name in ["tone.m4a", "tone.mp3", "tone.aac", "tone.flac", "tone.caf", "tone.aiff"] {
            let file = fixtures.appendingPathComponent(name), copy = try XCTUnwrap(tones.playableFile(file.path), name)
            let sound = try LoomAudioPayload.decodeFile(Data(contentsOf: file), limits: limits), wave = try Data(contentsOf: URL(fileURLWithPath: copy))
            let played = try LoomAudioPayload.decodeWave(wave, limits: limits)
            XCTAssertEqual([UInt8](wave[20..<24] + wave[34..<36]), [1, 0, UInt8(sound.channels), 0, 16, 0], name)
            XCTAssertEqual([played.sampleRate, played.channels, played.frames], [sound.sampleRate, sound.channels, sound.frames], name)
            XCTAssertTrue(zip(played.samples, sound.samples).allSatisfy { abs($0 - max(-1, min(1, $1))) < 0.0001 }, name)
            XCTAssertEqual(tones.playableFile(copy), copy, name)
            let written = try FileManager.default.attributesOfItem(atPath: copy)[.systemFileNumber] as? Int
            XCTAssertEqual(tones.playableFile(file.path), copy, name)
            XCTAssertEqual(try FileManager.default.attributesOfItem(atPath: copy)[.systemFileNumber] as? Int, written, name)
        }
        let exact = LoomAudioPayload(sampleRate: 8000, channels: 2, frames: 3, samples: [0, 1, -1, 0.5, 2, -2]), wave = folder.appendingPathComponent("exact.wav")
        try Data(HostSounds.wave(exact)).write(to: wave)
        XCTAssertEqual(try Data(contentsOf: URL(fileURLWithPath: XCTUnwrap(tones.playableFile(wave.path)))).suffix(12), Data([0, 0, 0, 0x40, 0xff, 0x7f, 0xff, 0x7f, 0x01, 0x80, 0x01, 0x80]))
        try silence.write(to: wave)
        for file in [wave, fixtures.appendingPathComponent("tone.ogg")] { XCTAssertEqual(tones.playableFile(file.path), file.path) }
        let telephone = folder.appendingPathComponent("telephone.wav")
        try (silence.prefix(20) + [7, 0] + silence.dropFirst(22)).write(to: telephone)
        for file in [fixtures.appendingPathComponent("tone.opus"), telephone, folder, folder.appendingPathComponent("missing.m4a")] { XCTAssertNil(tones.playableFile(file.path), file.path) }
        XCTAssertEqual(try FileManager.default.contentsOfDirectory(atPath: folder.appendingPathComponent("cache/tones").path).count, 7)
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

    func testNamesComeFromTheThemeOfTheUserFirst() throws {
        let user = try theme("user", ["complete.oga", "camera.disabled"])
        let system = try theme("system", ["complete.oga", "bell.wav", "message-new.ogg", "camera.oga"])
        let sounds = HostSounds(folders: [user, system])
        XCTAssertEqual(sounds.file(named: "complete")?.path, user.appendingPathComponent("complete.oga").path)
        XCTAssertEqual(sounds.file(named: "bell")?.path, system.appendingPathComponent("bell.wav").path)
        XCTAssertEqual(sounds.file(named: "message-new-instant")?.path, system.appendingPathComponent("message-new.ogg").path)
        XCTAssertNotNil(sounds.makeSound(named: "Glass"))
        for name in ["", "missing", "camera", "../system/bell", ".hidden"] { XCTAssertNil(sounds.file(named: name), name) }
    }

    func testTheThemeFoldersFollowTheEnvironment() {
        func folders(_ environment: [String: String]) -> [String] { HostSounds.themeFolders(environment: environment, home: "/home/me").map(\.path) }
        let end = "/sounds/freedesktop/stereo"
        XCTAssertEqual(folders([:]), ["/home/me/.local/share", "/usr/local/share", "/usr/share"].map { $0 + end })
        XCTAssertEqual(folders(["XDG_DATA_HOME": "/data", "XDG_DATA_DIRS": "relative:/app/share"]), ["/data", "/app/share"].map { $0 + end })
        XCTAssertEqual(folders(["XDG_DATA_HOME": "relative", "XDG_DATA_DIRS": "/app/share"]), ["/home/me/.local/share", "/app/share"].map { $0 + end })
        XCTAssertEqual(folders(["XDG_DATA_HOME": "/data", "XDG_DATA_DIRS": "relative:other"]), ["/data", "/usr/local/share", "/usr/share"].map { $0 + end })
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

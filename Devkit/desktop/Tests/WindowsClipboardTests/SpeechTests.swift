#if os(Windows) && LOOM_PLATFORM_SERVICES
import Foundation
import PlatformServices
import XCTest
@testable import WindowsClipboard

final class SpeechTests: XCTestCase {
    func testThePlatformOffersTheInstalledRecognizers() {
        let speech = WindowsPlatform(FakeOwner()).speech
        XCTAssertTrue(speech is HostSpeech)
        XCTAssertEqual(speech.isSupported, !speech.supportedLocales.isEmpty)
        for locale in speech.supportedLocales { XCTAssertTrue(speech.isAvailable(locale: locale, requiresOnDevice: true)) }
        speech.makeRecognizer(locale: "loom-missing", requiresOnDevice: true, punctuates: { false }) { XCTAssertNil($0) }
    }

    func testAMissingRecognizerEndsOnceAndNothingArrivesAfterCancelling() {
        let recognizer = HostSpeechRecognizer("loom-missing"), task = recognizer.makeTask(sampleRate: 16_000), cancelled = recognizer.makeTask(sampleRate: 16_000)
        let ended = expectation(description: "end")
        task.append([1])
        for _ in 0..<2 {
            task.start {
                XCTAssertTrue(Thread.isMainThread)
                XCTAssertEqual($0, .ended(.failed))
                ended.fulfill()
            }
        }
        cancelled.start { XCTFail("\($0)") }
        cancelled.cancel()
        cancelled.start { XCTFail("\($0)") }
        wait(for: [ended], timeout: 10)
        task.append([1])
        task.endAudio()
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.2))
    }

    func testASpokenSentence() throws {
        guard let file = ProcessInfo.processInfo.environment["LOOM_SPEECH_SMOKE"] else { throw XCTSkip() }
        let bytes = [UInt8](try Data(contentsOf: URL(fileURLWithPath: file)))
        let samples = stride(from: 0, to: bytes.count - 1, by: 2).map { Float(Int16(bitPattern: UInt16(bytes[$0]) | UInt16(bytes[$0 + 1]) << 8)) / 32_768 }
        let speech = WindowsPlatform(FakeOwner()).speech
        var made: PlatformSpeechRecognizer?
        speech.makeRecognizer(locale: "en-US", requiresOnDevice: true, punctuates: { true }) { made = $0 }
        let recognizer = try XCTUnwrap(made), cancelled = recognizer.makeTask(sampleRate: 16_000), task = recognizer.makeTask(sampleRate: 16_000)
        var partial: [String] = [], phrases: [String] = []
        let ended = expectation(description: "end")
        cancelled.start { XCTFail("\($0)") }
        task.start {
            XCTAssertTrue(Thread.isMainThread)
            switch $0 {
            case let .transcript(text, _, isFinal): if isFinal { phrases.append(text) } else { partial.append(text) }
            case let .ended(reason):
                XCTAssertEqual(reason, .stopped)
                ended.fulfill()
            }
        }
        for start in stride(from: 0, to: samples.count, by: 1_600) {
            let part = Array(samples[start..<min(start + 1_600, samples.count)])
            cancelled.append(part)
            task.append(part)
        }
        cancelled.cancel()
        task.endAudio()
        wait(for: [ended], timeout: 60)
        XCTAssertFalse(partial.isEmpty)
        XCTAssertTrue(phrases.joined(separator: " ").lowercased().contains("good morning"), "\(phrases)")
    }
}
#endif

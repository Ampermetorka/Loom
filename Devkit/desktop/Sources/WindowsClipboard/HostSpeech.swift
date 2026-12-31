#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import PlatformServices

final class HostSpeech: PlatformSpeech {
    private static let lock = NSLock()
    private static var locales: [String] = []

    var isSupported: Bool { !supportedLocales.isEmpty }
    var supportedLocales: [String] {
        Self.lock.withLock {
            Self.locales = []
            loom_speech_locales { HostSpeech.locales.append(String(cString: $0)) }
            return Self.locales
        }
    }

    func requestAuthorization(_ completion: @escaping (Bool) -> Void) { completion(isSupported) }
    func isAvailable(locale: String, requiresOnDevice: Bool) -> Bool { loom_speech_supports(locale) }
    func makeRecognizer(locale: String, requiresOnDevice: Bool, punctuates: @escaping () -> Bool, completion: @escaping (PlatformSpeechRecognizer?) -> Void) {
        completion(loom_speech_supports(locale) ? HostSpeechRecognizer(locale) : nil)
    }
}

final class HostSpeechRecognizer: PlatformSpeechRecognizer {
    private let locale: String

    init(_ locale: String) { self.locale = locale }

    func makeTask(sampleRate: Double) -> PlatformSpeechTask { HostSpeechTask(loom_speech_open(locale, sampleRate)) }
}

private final class HostSpeechTask: PlatformSpeechTask {
    private static let lock = NSLock()
    private static var handlers: [UInt32: (PlatformSpeechEvent) -> Void] = [:]
    let audioLimit: TimeInterval? = nil
    private let id: UInt32

    init(_ id: UInt32) { self.id = id }

    deinit { cancel() }

    func start(_ handler: @escaping (PlatformSpeechEvent) -> Void) {
        Self.lock.withLock {
            guard loom_speech_start(id, { HostSpeechTask.receive($0, $1, String(cString: $2)) }) else { return }
            Self.handlers[id] = handler
        }
    }

    func append(_ samples: [Float]) { loom_speech_samples(id, samples, samples.count) }
    func endAudio() { loom_speech_finish(id) }
    func cancel() {
        loom_speech_close(id)
        _ = Self.lock.withLock { Self.handlers.removeValue(forKey: id) }
    }

    private static func receive(_ id: UInt32, _ event: LoomSpeechEvent, _ text: String) {
        WindowsPlatform.onMain {
            let handler = Self.lock.withLock { Self.handlers[id] }
            switch event {
            case .partial: handler?(.transcript(text, confidence: nil, isFinal: false))
            case .phrase: handler?(.transcript(text, confidence: nil, isFinal: true))
            case .stopped, .failed:
                _ = Self.lock.withLock { Self.handlers.removeValue(forKey: id) }
                handler?(.ended(event == .stopped ? .stopped : .failed))
            }
        }
    }
}
#endif

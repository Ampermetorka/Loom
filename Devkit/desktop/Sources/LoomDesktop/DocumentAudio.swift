#if LOOM_PORTABLE
import CLoomBridge
import CLoomHost
import Foundation
import LoomAudio
import LoomBridge
import LoomRenderer
import protocol LoomUI.LoomAudioAssetSource

final class HostSoundFiles: LoomAudioAssetSource {
    private let object: LoomBridgeObject
    let audioAssetScope: String

    private init(_ object: LoomBridgeObject) {
        self.object = object
        audioAssetScope = "loom-sound-files:\(object.id)"
    }

    convenience init(_ source: URL, starts: Bool = false, advice: String = "") throws {
        let path = [UInt8](source.path.utf8)
        let note = [UInt8](advice.utf8)
        let answer = loom_audio_files_open(path, path.count, false, starts, 0, note, note.count)
        if answer.length > 0 { throw Failure(String(decoding: try answer.bytes(), as: UTF8.self)) }
        self.init(try LoomBridgeObject(answer))
    }

    static func found(_ file: URL, starts: Bool = false, advice: String = "") -> HostSoundFiles? {
        let path = [UInt8](file.path.utf8)
        let note = [UInt8](advice.utf8)
        let answer = loom_audio_files_open(path, path.count, true, starts, 0, note, note.count)
        if answer.length > 0 {
            if let text = try? answer.bytes() { Log.warn(String(decoding: text, as: UTF8.self)) }
            return nil
        }
        guard let object = try? LoomBridgeObject(answer) else { return nil }
        return HostSoundFiles(object)
    }

    func audioPayloadData(named name: String) -> Data? { nil }
}

enum HostAudio {
    private static var unknown: Set<String> = []

    static func install(advice: String = "") {
        #if !os(Windows)
        loom_host_attend { RunLoopAlarm.attend { _ = RunLoop.main.run(mode: .default, before: .distantPast) } }
        #elseif !LOOM_PLATFORM_SERVICES
        loom_host_attend { RunLoopAlarm.attend(Desktop.runMainQueue) }
        #endif
        if LoomAudio.soundLoader == nil {
            LoomAudio.soundLoader = { name, finish in
                if unknown.count < 256, unknown.insert(name).inserted { Log.warn("no sound \"\(name)\"" + advice) }
                finish(nil)
            }
        }
        LoomAudio.install()
    }
}
#endif

import Foundation
import LoomCore

enum LoomGlideTrace {
    #if DEBUG || LOOM_BENCH
    private static let file: FileHandle? = {
        guard let path = ProcessInfo.processInfo.environment["LOOM_GLIDE_TRACE_FILE"], !path.isEmpty else { return nil }
        FileManager.default.createFile(atPath: path, contents: nil)
        return FileHandle(forWritingAtPath: path)
    }()

    static let enabled: Bool = {
        _ = LoomTraceClock.origin
        return file != nil
    }()

    static func log(_ message: @autoclosure () -> String) {
        guard enabled, let file else { return }
        let line = String(format: "%9.3f %@ glide.", LoomHostClock.now - LoomTraceClock.origin, Thread.isMainThread ? "M" : "q") + message() + "\n"
        file.write(Data(line.utf8))
    }

    #else
    static let enabled = false

    @inline(__always) static func log(_ message: @autoclosure () -> String) {}

    static func f(_ v: CGFloat) -> String { "" }
    #endif
}

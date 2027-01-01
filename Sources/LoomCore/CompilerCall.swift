import CLoomBridge
import Foundation
import LoomBridge

package enum LoomCompilerCall {
    private static let key = "LoomCompiler.resolve"

    package static func run(_ resolve: @escaping (UInt32, [UInt8]) -> [UInt8]?) -> LoomBridgeAnswer {
        let thread = Thread.current.threadDictionary, previous = thread[key]
        thread[key] = resolve
        defer { thread[key] = previous }
        return loom_compiler_run { _, kind, request, length in
            var question = [UInt8](repeating: 0, count: length)
            guard let resolve = Thread.current.threadDictionary[LoomCompilerCall.key] as? (UInt32, [UInt8]) -> [UInt8]?,
                  loom_bridge_read(request, &question, length), let bytes = resolve(kind, question) else { return }
            _ = loom_page_answer(request, bytes, bytes.count)
        }
    }

    package static func answer(_ request: String, _ source: [UInt8] = []) -> [UInt8] {
        (try? run { kind, _ in kind == 0 ? Array(request.utf8) : kind == 3 ? source : nil }.bytes()) ?? []
    }
}

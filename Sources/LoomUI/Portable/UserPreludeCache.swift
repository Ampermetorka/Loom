import Foundation
import LoomCore

extension LoomUserPrelude.Entry {
    var fields: [String] {
        switch compiled {
        case .memory: return ["memory", servedKey, key]
        case .file: return ["file", servedKey, key]
        case .served: return ["served", servedKey, key]
        case let .failure(reason): return ["failure", servedKey, key, reason]
        }
    }

    init?(fields: [String]) {
        guard fields.count >= 3 else { return nil }
        let compiled: LoomUserPrelude.Compiled
        switch fields[0] {
        case "file": compiled = .file
        case "served": compiled = .served
        case "failure" where fields.count == 4: compiled = .failure(fields[3])
        default: return nil
        }
        self.init(servedKey: fields[1], key: fields[2], compiled: compiled)
    }
}

extension LoomUserPrelude {
    struct Build {
        let abi: String
        let trust: LoomTrust
        let refusesSensitive: Bool

        func cacheKey(id: String, source: Data, prelude: String, keepsSensitive: Bool) -> String {
            let sensitive = refusesSensitive && !keepsSensitive ? "refuses sensitive" : "allows sensitive"
            let parts = ["loom-user-prelude-v\(cacheVersion)", abi, "trust \(trust.rawValue)", sensitive, id, prelude, LoomOverrideRecord.sha256(source)]
            return LoomOverrideRecord.sha256(parts.joined(separator: "\n"))
        }
    }
}

import Foundation

public enum LoomHostModules {
    private static let lock = NSLock()
    private static var modules: [String: String] = [:]

    public static func register(_ path: String, text: String) {
        guard isHostPath(path) else { return }
        lock.lock()
        defer { lock.unlock() }
        guard modules[path] != text else { return }
        modules[path] = text
    }

    public static func text(_ path: String) -> String? {
        lock.lock()
        defer { lock.unlock() }
        return modules[path]
    }

    public static var names: [String] {
        lock.lock()
        defer { lock.unlock() }
        return modules.keys.sorted()
    }

    public static var source: String {
        lock.lock()
        defer { lock.unlock() }
        return modules.keys.sorted().map { "\($0)\n\(modules[$0] ?? "")" }.joined(separator: "\n")
    }

    public static func isHostPath(_ path: String) -> Bool {
        guard let colon = path.firstIndex(of: ":"), colon != path.startIndex, !path.hasPrefix("loom:") else { return false }
        let name = path[path.index(after: colon)...]
        return !name.isEmpty && path[..<colon].allSatisfy { $0.isLetter }
            && name.allSatisfy { $0.isLetter || $0.isNumber || $0 == "." || $0 == "-" }
    }
}

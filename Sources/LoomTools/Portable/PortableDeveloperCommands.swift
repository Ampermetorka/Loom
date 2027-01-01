import Foundation
import LoomCompiler
@_spi(LoomTools) import LoomCore
@_spi(LoomTools) import LoomUI

public enum LoomPortableFind {
    public static func matchingStrings(_ query: String, in table: [String: String], limit: Int = 15) -> [(key: String, value: String)] {
        guard let data = try? LoomToolRequest.run("matches", ["query": query, "strings": table, "limit": limit]),
              let pairs = try? JSONDecoder().decode([[String]].self, from: data) else { return [] }
        return pairs.compactMap { $0.count == 2 ? ($0[0], $0[1]) : nil }
    }
}

public enum LoomPortableAST {
    public static let maxDiffLines = 80
    static let largeDiff = "the change is too large to diff"

    public static func shortDiff(from old: String, to new: String, name: String) -> String {
        guard old != new else { return "" }
        return LoomTextMerge.unifiedDiff(from: old, to: new, name: name + ".loom", limit: maxDiffLines) ?? largeDiff
    }

    public static func apply(_ edits: [[String: Any]], to base: String) throws -> String {
        struct Plan: Decodable {
            let source: String
            let operation: [String: String]?
            let fallback: String?
            let next: Int
        }
        var text = base
        var index = 0
        while index < edits.count {
            let request: [String: Any] = ["source": text, "edits": edits, "index": index]
            let plan = try JSONDecoder().decode(Plan.self, from: LoomToolRequest.run("edits", request))
            text = plan.source
            index = plan.next
            if let operation = plan.operation {
                do { text = try (LoomCompilation.editSource ?? LoomElementSource.edit)(text, operation) }
                catch {
                    guard let fallback = plan.fallback else { throw error }
                    text = fallback
                }
            }
        }
        guard text != base else { throw LoomToolError("the edits change nothing") }
        return text
    }
}

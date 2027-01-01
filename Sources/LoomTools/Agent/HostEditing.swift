import Foundation
import LoomCompiler
import LoomCore
@_spi(LoomTools) import LoomUI

extension LoomDirectoryHost {
    @discardableResult
    func edit(_ op: String, id: String, _ fields: [String: Any?] = [:]) throws -> [String: Any] {
        let screen: [String: Any?] = ["noted": true, "limit": LoomPortableAST.maxDiffLines,
                                      "base source": id == LoomOverrideHistory.componentsID ? nil : bundledSource(of: id)]
        let reply = try resolver.edit(op, id: id, screen.merging(fields) { $1 })
        guard reply["candidate"] == nil else { return reply }
        return (reply["cursor"] as? [String: Any] ?? [:]).merging(["diff": reply["diff"] as? String ?? LoomPortableAST.largeDiff]) { $1 }
    }

    func writeScreen(id: String, source: String, request: String, from: String?) throws -> [String: Any] {
        if resolver.tracksVersions && bundledSource(of: id) == nil { throw LoomToolError("no baseline source for \(id)") }
        return try edit("write", id: id, ["source": source, "request": request, "checked": LoomOverrideRecord.sha256(source), "from": from.map(LoomOverrideRecord.sha256)])
    }

    public func history(id: String) throws -> LoomOverrideHistory {
        try LoomOverrideHistory(resolver.edit("history", id: id))
    }

    func moveHistory(id: String, _ op: String, _ count: Int) throws -> [String: Any] {
        if id != LoomOverrideHistory.componentsID, let problem = changeRefusal(id: id) { throw LoomToolError(problem) }
        let reply = try edit(op, id: id, ["count": count])
        guard let candidate = reply["candidate"] as? String else { return reply }
        if let problem = problem(with: candidate, id: id) {
            throw LoomToolError("version \(reply["version"] as? Int ?? 0) of \(id) no longer fits the screen: \(problem)")
        }
        return try edit(op, id: id, ["count": count, "checked": reply["checked"], "from": reply["from"]])
    }

    private func problem(with candidate: String, id: String) -> String? {
        if id == LoomOverrideHistory.componentsID { return componentsProblem(candidate) }
        if resolver.isModule(id) { return resolver.validateModule(id: id, source: candidate) }
        return bundledDocument(of: id).flatMap { resolver.validate(id: id, source: candidate, bundled: $0) }
    }

    func componentsProblem(_ source: String) -> String? {
        do {
            let libraries = overrideLibraries
            for (text, base) in [(source + "\nText(\"\")", prelude), ("Text(\"\")", [prelude, source].compactMap { $0 }.joined(separator: "\n"))] {
                let document = try LoomCompilation.document(text, prelude: base, libraries: libraries, trust: overrideTrust)
                if let problem = libraries.violation(document, trust: overrideTrust) { return "components do not compile: \(problem)" }
            }
            return nil
        } catch {
            return "components do not compile: \(error)"
        }
    }
}

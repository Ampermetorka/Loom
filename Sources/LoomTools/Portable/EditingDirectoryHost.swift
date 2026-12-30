import Foundation
import LoomCompiler
import LoomCore
@_spi(LoomTools) import LoomUI

public class LoomEditingDirectoryHost: LoomReadingDirectoryHost, LoomEditingHost {
    public var historyStore: LoomOverrideHistoryStore { LoomOverrideHistoryStore(resolver: resolver) }

    public func writeDraft(id: String, source: String) -> Bool { false }

    private func edit(_ op: String, id: String, _ fields: [String: Any?] = [:], signs: Bool = true) throws -> [String: Any] {
        let screen: [String: Any?] = ["noted": true, "limit": LoomPortableAST.maxDiffLines,
                                      "base source": id == LoomOverrideHistory.componentsID ? nil : bundledSource(of: id)]
        do { return try resolver.edit(op, id: id, screen.merging(fields) { $1 }, signs: signs) } catch let e as LoomOverrideError { throw LoomToolError(e.description) }
    }

    private func change(_ reply: [String: Any]) -> LoomScreenChange {
        (reply["cursor"] as? [String: Any] ?? [:], reply["diff"] as? String ?? LoomPortableAST.largeDiff)
    }

    @discardableResult
    public func writeScreen(id: String, source: String, request: String, from: String?) throws -> LoomScreenChange {
        guard LoomScreenResolver.isValidScreenId(id) else { throw LoomToolError("bad screen id") }
        if resolver.tracksVersions && bundledSource(of: id) == nil { throw LoomToolError("no baseline source for \(id)") }
        return change(try edit("write", id: id, ["source": source, "request": request, "checked": LoomOverrideRecord.sha256(source),
                                                 "from": from.map { LoomOverrideRecord.sha256($0) }]))
    }

    public func revertScreen(id: String) throws -> LoomScreenChange {
        guard LoomScreenResolver.isValidScreenId(id) else { throw LoomToolError("bad screen id") }
        return change(try edit("remove", id: id))
    }

    @discardableResult
    public func writeComponents(_ source: String, request: String) throws -> LoomScreenChange {
        change(try edit("write", id: LoomOverrideHistory.componentsID, ["source": source, "request": request]))
    }

    public func revertComponents() throws -> LoomScreenChange { change(try edit("remove", id: LoomOverrideHistory.componentsID)) }

    public func history(id: String) throws -> LoomOverrideHistory {
        guard LoomOverrideHistory.isValidID(id) else { throw LoomToolError("bad screen id") }
        do { return try historyStore.history(id: id) } catch let e as LoomOverrideError { throw LoomToolError(e.description) }
    }

    public func moveHistory(id: String, _ move: LoomOverrideHistory.Move) throws -> LoomScreenChange {
        guard LoomOverrideHistory.isValidID(id) else { throw LoomToolError("bad screen id") }
        if id != LoomOverrideHistory.componentsID, let problem = changeRefusal(id: id) { throw LoomToolError(problem) }
        let (op, count): (String, Int) = switch move {
        case let .undo(count): ("undo", count)
        case let .redo(count): ("redo", count)
        case let .goto(number): ("goto", number)
        }
        var reply = try edit(op, id: id, ["count": count])
        if let candidate = reply["candidate"] as? String {
            if let problem = problem(with: candidate, id: id) {
                throw LoomToolError("version \(reply["version"] as? Int ?? 0) of \(id) no longer fits the screen: \(problem)")
            }
            reply = try edit(op, id: id, ["count": count, "checked": reply["checked"], "from": reply["from"]])
        }
        return change(reply)
    }

    private func problem(with candidate: String, id: String) -> String? {
        if id == LoomOverrideHistory.componentsID { return LoomEditingTools.componentsProblem(candidate, host: self) }
        if resolver.isModule(id) { return resolver.validateModule(id: id, source: candidate) }
        return bundledDocument(of: id).flatMap { resolver.validate(id: id, source: candidate, bundled: $0) }
    }
}

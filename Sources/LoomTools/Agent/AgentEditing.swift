import Foundation
import LoomCompiler
import LoomCore
@_spi(LoomTools) import LoomUI

extension LoomAgentTools {
    func change(_ name: String, _ args: [String: Any]) throws -> [String: Any] {
        switch name {
        case "loom_write_screen", "loom_edit_screen":
            let id = try screenId(args)
            let source = try name == "loom_write_screen" ? string(args, "source") : patched(id: id, args["edits"])
            var report = try check(source, id: id)
            report["installed"] = false
            guard report["errors"] == nil, report["contract"] == nil else { return report }
            let original = host.draft(of: id) ?? host.source(of: id)
            if host.moduleImporters(of: id) == nil, let original, !reviewChange(id: id, original: original, source: source, into: &report) { return report }
            guard args["dry_run"] as? Bool != true else { return report }
            guard original == (host.draft(of: id) ?? host.source(of: id)) else { throw LoomToolError("Screen changed during validation") }
            if args["apply"] as? Bool != true, host.writeDraft(id: id, source: source) {
                return Self.drafted(id, report: report)
            }
            let from = host.draft(of: id) == nil ? original : nil
            var installed = try host.writeScreen(id: id, source: source, request: (args["request"] as? String) ?? "", from: from)
            installed["diff"] = ""
            return installed.merging(report.filter { Self.reviewed.contains($0.key) }) { $1 }
        case "loom_revert_screen":
            return try host.edit("remove", id: screenId(args))
        case "loom_history":
            return try host.history(id: try historyId(args)).report
        case "loom_undo", "loom_redo", "loom_goto":
            let id = try historyId(args)
            if name == "loom_goto", let element = args["element"] as? String {
                guard let current = host.source(of: id), host.draft(of: id) == nil else { throw LoomToolError("Save the screen first") }
                var edit = ["op": "restore", "element": element, "prior": try historical(id, args, "version")]
                edit["property"] = args["property"] as? String
                let source = try (LoomCompilation.editSource ?? LoomElementSource.edit)(current, edit)
                return try dispatch("loom_edit_screen", ["id": id, "edits": [["old": current, "new": source]], "request": "Restore " + element, "apply": true])
            }
            if args["property"] != nil { throw LoomToolError("Specify an element to restore") }
            guard let number = try name == "loom_goto" ? count(args, "version") : count(args, "steps") ?? 1 else { throw LoomToolError("missing version; see loom_history") }
            return try host.moveHistory(id: id, String(name.dropFirst("loom_".count)), number)
        case "loom_read_components":
            let source = host.components()
            let constants = try components("overridden", ["source": source, "prelude": host.prelude])
            return refusedComponents.merging(constants) { $1 }.merging(["source": source]) { $1 }
        case "loom_write_components":
            let source = try string(args, "source")
            if let problem = host.componentsProblem(source) { throw LoomToolError(problem) }
            let refused = refusedComponents
            if args["dry_run"] as? Bool == true {
                let diff = LoomTextMerge.unifiedDiff(from: host.components(), to: source, name: "components.loom") ?? ""
                return try refused.merging(components("declared", ["source": source])) { $1 }.merging(["written": false, "diff": diff]) { $1 }
            }
            return try refused.merging(host.edit("write", id: LoomOverrideHistory.componentsID, ["source": source, "request": args["request"] as? String])) { $1 }
        case "loom_revert_components":
            return try host.edit("remove", id: LoomOverrideHistory.componentsID)
        default:
            return try read(name, args)
        }
    }

    private func components(_ op: String, _ fields: [String: Any?]) throws -> [String: Any] {
        try host.resolver.edit(op, id: LoomOverrideHistory.componentsID, fields, signs: false)
    }

    private var refusedComponents: [String: Any] {
        host.resolver.componentsProblem.map { ["problem": $0] } ?? [:]
    }

    func historical(_ id: String, _ args: [String: Any], _ key: String) throws -> String {
        guard let number = try count(args, key) else { throw LoomToolError("Missing " + key) }
        if number == 0, let source = host.bundledSource(of: id) { return source }
        guard let version = try host.history(id: id).versions.first(where: { $0.version == number }) else { throw LoomToolError("No such version") }
        return version.source
    }

    func historyId(_ args: [String: Any]) throws -> String {
        let id = try string(args, "id")
        guard id != LoomOverrideHistory.componentsID else { return id }
        let screen = try screenId(args)
        if let problem = host.changeRefusal(id: screen) { throw LoomToolError(problem) }
        return screen
    }

    private static let reviewed: Set<String> = ["changes", "transaction", "findings", "diff"]

    static func drafted(_ id: String, report: [String: Any]) -> [String: Any] {
        ["installed": false, "draft": true, "id": id,
         "note": "Saved as the unapplied change in the open editor. The user applies it with Run; to apply it yourself when asked, call again with apply true."]
            .merging(report.filter { reviewed.contains($0.key) }) { $1 }
    }
}

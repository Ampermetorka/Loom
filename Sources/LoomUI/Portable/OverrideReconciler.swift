import Foundation
import LoomCore

public final class LoomOverrideReconciler {
    public typealias Outcome = LoomOverrideOutcome
    public static let maxOverrides = LoomOverrideReconciliationPolicy.maxOverrides
    public static let sourceUnavailable = LoomOverrideReconciliationPolicy.sourceUnavailable

    public let resolver: LoomScreenResolver
    public var baseSource: (String) -> String?
    public var bundledDocument: (String) -> Document?

    public init(resolver: LoomScreenResolver, baseSource: @escaping (String) -> String?, bundledDocument: @escaping (String) -> Document?) {
        self.resolver = resolver
        self.baseSource = baseSource
        self.bundledDocument = bundledDocument
    }

    public func overrideIDs() -> [String] {
        guard let directory = resolver.directory else { return [] }
        let names = (try? FileManager.default.contentsOfDirectory(atPath: directory.path)) ?? []
        let ids = names.filter { $0.hasSuffix(".loom") && !LoomOverrideFileRules.isTemplate($0) && $0 != "components.loom" }
            .map { String($0.dropLast(".loom".count)) }
            .filter { LoomScreenResolver.isValidScreenId($0) }
        return Array(ids.sorted().prefix(LoomOverrideReconciler.maxOverrides))
    }

    public func needsWork(id: String) -> Bool {
        guard resolver.tracksVersions, let current = resolver.currentBase(id: id), !resolver.isLocked(id), let directory = resolver.directory,
              let data = try? resolver.readSource(directory.appendingPathComponent(id + ".loom")) else { return false }
        let policy = LoomOverrideReconciliationPolicy(stored: resolver.record(id: id), hash: LoomOverrideRecord.sha256(data))
        return policy.outcome(for: current) == nil
    }

    public func staleIDs(_ ids: Set<String>? = nil) -> [String] {
        overrideIDs().filter { (ids?.contains($0) ?? true) && needsWork(id: $0) }
    }

    @discardableResult
    public func reconcile(ids: Set<String>? = nil) -> [String: Outcome] {
        var outcomes: [String: Outcome] = [:]
        for id in overrideIDs() where ids?.contains(id) ?? true {
            outcomes[id] = reconcile(id: id)
        }
        return outcomes
    }

    public func reconcile(id: String) -> Outcome {
        do {
            let base = baseSource(id), bundled = bundledDocument(id)
            let screen: [String: Any?] = ["base source": base, "exists": bundled != nil || resolver.isModule(id)]
            var answer = try resolver.edit("follow", id: id, screen)
            if let candidate = answer["candidate"] as? String {
                let problem = bundled.map { resolver.validate(id: id, source: candidate, bundled: $0) } ?? resolver.validateModule(id: id, source: candidate)
                let checked: [String: Any?] = ["checked": answer["checked"], "from": answer["from"], "problem": problem]
                answer = try resolver.edit("follow", id: id, screen.merging(checked) { $1 })
            }
            return LoomOverrideOutcome(answer)
        } catch { return .skipped("\(error)") }
    }

    public func records() -> [LoomOverrideRecord] {
        overrideIDs().compactMap { resolver.record(id: $0) }
    }

    public func pending() -> [LoomOverrideRecord] {
        records().filter { $0.state == .pending }
    }

    public func previousSource(id: String) -> String? {
        guard let directory = resolver.directory, LoomScreenResolver.isValidScreenId(id),
              let data = try? resolver.readSource(directory.appendingPathComponent(id + ".loom")) else { return nil }
        return String(data: data, encoding: .utf8)
    }

    public func markRedoRequested(id: String) { _ = try? resolver.edit("requested", id: id) }

    public func markFailed(id: String, reason: String) throws { _ = try resolver.edit("failed", id: id, ["reason": reason]) }

    public func retry(id: String) throws { _ = try resolver.edit("waiting", id: id) }
}

import Foundation
import LoomCompiler
import LoomCore
import LoomUI

public struct LoomDeveloperCommand {
    public typealias Result = LoomPortableCommandLine.CommandOutcome

    public static let commands = LoomPortableCommandLine.sharedCommands.union(["task", "previews", "record", "budget", "bench", "validate", "query", "test", "shot", "tree", "profile", "run", "help", "--help", "-h"])
    public static func usage(_ program: String = "loomc") -> String {
        let usage = LoomToolRequest.usage(program, ["--host-prelude"], developer: true)
        return program == "loom" ? usage : usage.replacingOccurrences(
            of: "(?m)^  \(NSRegularExpression.escapedPattern(for: program)) (test|tree|run|budget|profile|validate|query|record|shot|bench) ", with: "  loom-tools $1 ", options: .regularExpression)
    }

    private let currentDirectory: URL
    public let program: String

    public init(currentDirectory: URL = URL(fileURLWithPath: FileManager.default.currentDirectoryPath), program: String = "loomc") {
        self.currentDirectory = currentDirectory.standardizedFileURL
        self.program = program
    }

    public func run(_ input: [String]) -> Result {
        do {
            return try dispatch(input)
        } catch {
            let message = String(describing: error)
            return Result(ok: false, message: message, payload: ["error": message], isStderr: true)
        }
    }

    private func dispatch(_ arguments: [String]) throws -> Result {
        let input = arguments.filter { $0 != "--json" }
        guard let command = input.first, !["help", "--help", "-h"].contains(command) else {
            let usage = Self.usage(program)
            return Result(ok: true, message: usage, payload: ["usage": usage])
        }
        switch command {
        case "test", "tree", "run", "budget", "profile", "validate", "query", "record", "shot", "bench":
            let message = "Run this command with loom-tools \(command)"
            return Result(ok: false, message: message, payload: ["error": message], exitCode: 2, isStderr: true)
        default:
            break
        }
        let tail = Array(input.dropFirst())
        if let outcome = try LoomPortableCommandLine.runShared(
            command,
            arguments: tail,
            host: .current,
            command: program,
            currentDirectory: currentDirectory
        ) {
            return outcome
        }
        let parsed = try LoomPortableCommandLine.parseSubcommand(command, arguments: tail, command: program)
        let env = try LoomPortableCommandLine.resolveEnvironment(parsed, host: .current, currentDirectory: currentDirectory)
        let positionals = parsed.positionals
        let values = parsed.values
        lazy var tools = LoomDeveloperTools(root: env.root, libraries: env.libraries, profile: env.profile, trust: env.trust)
        func result(_ message: String, _ payload: [String: Any], ok: Bool = true) -> Result {
            Result(ok: ok, message: message, payload: payload)
        }
        func screen(_ value: String) throws -> URL {
            try LoomPortableCheck.resolveScreen(value, root: env.root, currentDirectory: currentDirectory)
        }
        switch command {
        case "previews":
            let key = positionals[0]
            let component = key.hasPrefix("@") ? String(key.dropFirst()) : nil
            guard let variants = try JSONSerialization.jsonObject(with: Data(positionals[1].utf8)) as? [[String: Any]] else { throw LoomToolError("Expected a JSON variant array") }
            let output = local(positionals[2])
            guard output.pathExtension == "png" else { throw LoomToolError("Use a PNG destination") }
            let report = try tools.previews(component == nil ? screen(key) : nil, component: component, variants: variants, output: output)
            return result(LoomPortableCommandLine.jsonString(report), report)
        case "task":
            guard let attempts = Int(positionals[2]), let tokens = Int(values["--tokens"] ?? "4000") else { throw LoomToolError("Expected numeric budgets") }
            let file = try screen(positionals[0])
            let id = file.deletingPathExtension().lastPathComponent
            var args: [String: Any] = ["screen": id, "goal": positionals[1], "budget": attempts, "tokens": tokens, "dry_run": true]
            args["element"] = values["--element"]
            if let variants = values["--variants"] {
                args["variants"] = try JSONDecoder().decode([[String: [[String: String]]]].self, from: Data(variants.utf8))
            }
            let scratch = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
            try FileManager.default.createDirectory(at: scratch, withIntermediateDirectories: false)
            defer { try? FileManager.default.removeItem(at: scratch) }
            var context = tools.context(for: LoomScenario())
            context.libraries = tools.registry
            var night = LoomScenario()
            night.theme = "dark"
            let themes = [("light", context.theme), ("dark", tools.context(for: night).theme)]
            let host = LoomDirectoryHost(bundled: { [id: file] }, overrides: scratch, renderDirectory: scratch, prelude: env.profile.prelude,
                                         context: { context }, themes: { themes }, grantsAppAccess: true)
            let report = LoomAgentTools(host: host).call("loom_task", args)
            let success = ["satisfied", "success"].contains(report["stop"] as? String ?? "")
            return result(LoomPortableCommandLine.jsonString(report), report, ok: success)
        default:
            throw LoomToolError("unknown command \(command)")
        }
    }

    private func object<T: Encodable>(_ value: T) throws -> [String: Any] {
        guard let object = try JSONSerialization.jsonObject(with: JSONEncoder().encode(value)) as? [String: Any] else {
            throw LoomToolError("invalid report")
        }
        return object
    }

    private func local(_ path: String) -> URL {
        URL(fileURLWithPath: path, relativeTo: currentDirectory).standardizedFileURL
    }
}

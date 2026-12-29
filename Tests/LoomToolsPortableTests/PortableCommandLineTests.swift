import Foundation
import LoomCompiler
import LoomCore
@testable import LoomTools
import XCTest

final class PortableCommandLineTests: XCTestCase {
    func testCommandsOfTheMacToolSayThatTheyAreNotHere() throws {
        let folder = try temporaryFolder()
        let options = ["test": "--test", "shot": "--shot", "tree": "--inspect, or --shot with --tree", "query": "--query",
                       "validate": "--validate", "run": "--journal", "profile": "--profile", "budget": "--budget",
                       "record": "--record", "previews": "--previews", "task": "", "bench": ""]
        for (name, option) in options {
            let result = LoomPortableCommandLine.run(["loomc", name, "screen.loom"], currentDirectory: folder)
            let desktop = option.isEmpty ? "" : ". On Linux and Windows use LoomDesktop \(option) from Devkit/desktop"
            XCTAssertEqual(result.exitCode, 2, name)
            XCTAssertEqual(result.stderr, "loomc \(name) is only in the macOS loomc\(desktop)\n")
        }
    }

    func testCommandsOfTheMacToolAnswerWithOneJSONObject() throws {
        let folder = try temporaryFolder()
        let payload = try json(["test", "screen.loom", "--json"], exitCode: 2, in: folder)
        XCTAssertEqual(payload["ok"] as? Bool, false)
        XCTAssertEqual((payload["error"] as? String)?.hasPrefix("loomc test is only in the macOS loomc"), true)
    }

    func testOnlyAFileWithTheNameOfACommandIsCompiled() throws {
        let folder = try temporaryFolder()
        try FileManager.default.createDirectory(at: folder.appendingPathComponent("test"), withIntermediateDirectories: false)
        let directory = LoomPortableCommandLine.run(["loomc", "test"], currentDirectory: folder)
        XCTAssertEqual(directory.exitCode, 2)
        XCTAssertTrue(directory.stderr.hasPrefix("loomc test is only in the macOS loomc"), directory.stderr)
        try Data(#"Text("a")"#.utf8).write(to: folder.appendingPathComponent("run"))
        let file = LoomPortableCommandLine.run(["loomc", "run"], currentDirectory: folder)
        XCTAssertEqual(file.exitCode, 0, file.stderr)
    }

    private func json(_ arguments: [String], exitCode: Int32, in folder: URL) throws -> [String: Any] {
        let result = LoomPortableCommandLine.run(["loomc"] + arguments, currentDirectory: folder)
        XCTAssertEqual(result.exitCode, exitCode, result.stdout + result.stderr)
        XCTAssertEqual(result.stderr, "")
        return try XCTUnwrap(JSONSerialization.jsonObject(with: Data(result.stdout.utf8)) as? [String: Any], result.stdout)
    }

    func testLibraryManifestsReadLikeTheJSONDecoder() throws {
        let file = try temporaryFolder().appendingPathComponent("shop.json")
        let whole = #"{"name":"shop","summary":"S","binding":null,"extra":[1],"functions":[{"name":"shop.buy","parameters":["item","count"],"parameterDetails":[{"name":"item","type":"string","nullable":false},{"name":"count","type":"int","nullable":true}],"optional":1,"kind":"action","access":"app","summary":"Buys","permission":"shop.buy","returnType":null,"examples":["shop.buy(1)","x"],"sensitive":"money"}]}"#
        let edits: [(String, String)] = [
            ("", ""), (#""binding":null,"#, ""), (#""binding":null"#, #""binding":"Shop""#), (#""binding":null"#, #""binding":1"#),
            (#""optional":1"#, #""optional":1.0"#), (#""optional":1"#, #""optional":1.5"#), (#""optional":1"#, #""optional":true"#),
            (#""optional":1"#, #""optional":99999999999999999999"#), (#""optional":1"#, #""optional":01"#), (#""optional":1"#, #""optional":null"#),
            (#""optional":1,"#, ""), (#""nullable":true"#, #""nullable":1"#), (#""nullable":true"#, #""nullable":null"#), (#","nullable":true"#, ""),
            (#""summary":"S""#, #""summary":null"#), (#""summary":"S""#, #""summary":"\ud800""#), (#""summary":"S""#, #""summary":"😀""#),
            (#""summary":"S""#, "\"summary\":\"\u{1}\""), (#""parameters":["item","count"]"#, #""parameters":["item",2]"#),
            (#""parameters":["item","count"]"#, #""parameters":{}"#), (#""examples":["shop.buy(1)","x"]"#, #""examples":[null]"#),
            (#""examples":["shop.buy(1)","x"]"#, #""examples":[]"#), (#""functions":["#, #""functions":[null,"#), (#""functions":["#, ##""functions":[[],"##),
            (#""extra":[1]"#, #""extra":[1,]"#), (#""extra":[1]"#, #""name":"twice""#), (#""sensitive":"money""#, #""sensitive":7"#), ("}]}", "}]"),
        ]
        for (old, new) in edits {
            let text = old.isEmpty ? whole : whole.replacingOccurrences(of: old, with: new)
            XCTAssertTrue(old.isEmpty || text != whole, old)
            let data = Data(text.utf8)
            try data.write(to: file)
            let read = Result { try LoomPortableJSON.decode(LoomLibraryManifest.self, file: file, LoomLibraryManifest.init) }
            let expected = Result { try LoomPortableJSON.decode(LoomLibraryManifest.self, file: file) }
            switch (read, expected) {
            case let (.success(read), .success(expected)):
                let encoder = JSONEncoder()
                encoder.outputFormatting = .sortedKeys
                XCTAssertEqual(try encoder.encode(read), try encoder.encode(expected), new)
            case let (.failure(read), .failure(expected)): XCTAssertEqual("\(read)", "\(expected)", new)
            default: XCTFail("\(new): \(read) instead of \(expected)")
            }
        }
        try Data(whole.utf8).write(to: file)
        let buy = try XCTUnwrap(LoomLibraryManifest.load(file).functions.first)
        XCTAssertEqual(buy.sensitive, .money)
        XCTAssertEqual(buy.parameterTypes, ["string", "int?"])
        for sensitive in LoomSensitivity.allCases {
            try Data(whole.replacingOccurrences(of: "\"money\"", with: "\"\(sensitive)\"").utf8).write(to: file)
            XCTAssertEqual(try LoomLibraryManifest.load(file).functions.first?.sensitive, sensitive)
        }
        try Data(whole.replacingOccurrences(of: "\"money\"", with: "\"cash\"").utf8).write(to: file)
        XCTAssertThrowsError(try LoomLibraryManifest.load(file)) { XCTAssertEqual("\($0)", "invalid function sensitivity cash") }
    }

    func testTheListOfDocsDoesNotBuildTheLibraries() throws {
        let repo = try temporaryFolder()
        var registryBuilds = 0
        let lazyHost = LoomHostProfile(name: "Lazy", prelude: { nil }, libraries: {
            registryBuilds += 1
            return .standard
        })
        XCTAssertEqual(LoomPortableCommandLine.run(["loomc", "docs", "--repo", repo.path], host: lazyHost, currentDirectory: repo).exitCode, 0)
        XCTAssertEqual(registryBuilds, 0)
    }

    func testParseSubcommandHandlesFlagsRepeatableAndValidation() throws {
        let parsed = try LoomPortableCommandLine.parseSubcommand(
            "shot",
            arguments: ["card.loom", "--dark", "--library", "a.json", "--library", "b.json", "--rtl", "out.png", "--json"],
            allowed: ["--library", "--scenario"],
            flags: ["--dark", "--rtl"],
            command: "loomc"
        )
        XCTAssertTrue(parsed.wantsJSON)
        XCTAssertEqual(parsed.positionals, ["card.loom", "out.png"])
        XCTAssertEqual(parsed.libraries, ["a.json", "b.json"])
        XCTAssertEqual(parsed.flags, ["--dark", "--rtl"])
        XCTAssertThrowsError(try LoomPortableCommandLine.parseSubcommand("shot", arguments: ["--scenario", "a", "--scenario", "b"], allowed: ["--scenario"], command: "loomc"))
        XCTAssertThrowsError(try LoomPortableCommandLine.parseSubcommand("shot", arguments: ["--bogus"], allowed: ["--scenario"], command: "loomc"))
    }
}

import Foundation
import LoomCompiler
@_spi(LoomTools) import LoomCore
@testable import LoomTools
import LoomUI
import XCTest

final class RunnerHostFunctionTests: XCTestCase {
    func testTheRustRunnerAsksSwiftForItsOwnPureFunctions() throws {
        let price = LoomFunction("price", ["item"], parameterTypes: ["string"], returnType: "string",
                                 example: "shop.price(\"tea\")", summary: "Formats a price.")
        let libraries = LoomLibraries([LoomLibrary(name: "shop", summary: "Sample shop helpers.", functions: [price])])
        let caller = Thread.current
        var asked: [String] = []
        libraries.implement("shop.price") { arguments in
            XCTAssertTrue(Thread.current === caller)
            asked.append(arguments.first?.asString ?? "")
            return .string("$" + (arguments.first?.asString ?? ""))
        }
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("loom-runner-host-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        try "import shop\nText(shop.price(\"7\")).id(\"price\")".write(to: folder.appendingPathComponent("card.loom"), atomically: true, encoding: .utf8)
        let test = folder.appendingPathComponent("card.test.loom")
        try "test \"the price is the host's\" {\n    expect(element(\"price\").text == \"$7\")\n}\n".write(to: test, atomically: true, encoding: .utf8)

        var request: [String: Any] = ["path": test.path, "libraries": try libraries.libraries.values.map {
            try JSONSerialization.jsonObject(with: LoomLibraryManifest.data($0))
        }]
        func passed() throws -> Int? {
            let report = try JSONSerialization.jsonObject(with: LoomToolRequest.run("test", request))
            return (report as? [String: Any])?["passed"] as? Int
        }
        XCTAssertEqual(try passed(), 0, "without a host the function answers nothing")
        XCTAssertEqual(asked, [])

        let host = LoomFunctionHost(libraries: libraries)
        request["host"] = Int(try XCTUnwrap(host.id))
        XCTAssertEqual(try passed(), 1)
        XCTAssertEqual(Set(asked), ["7"])
        withExtendedLifetime(host) {}
    }

    func testTheRustRunnerTakesItsTextSizesFromTheHost() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("loom-runner-text-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        try "VStack { Text(\"Wide letters: WWWW\").id(\"title\") }".write(to: folder.appendingPathComponent("card.loom"), atomically: true, encoding: .utf8)
        let test = folder.appendingPathComponent("card.test.loom")
        try "test \"the letters are not the runner's own\" {\n    expect(element(\"title\").frame.width > 0 && element(\"title\").frame.width != 126 && element(\"title\").frame.height > 0)\n}\n".write(to: test, atomically: true, encoding: .utf8)

        var request: [String: Any] = ["path": test.path]
        func passed() throws -> Int? {
            let report = try JSONSerialization.jsonObject(with: LoomToolRequest.run("test", request))
            return (report as? [String: Any])?["passed"] as? Int
        }
        XCTAssertEqual(try passed(), 0, "without a host a letter is 7 points wide")
        let silent = LoomFunctionHost(libraries: LoomLibraries([]))
        request["host"] = Int(try XCTUnwrap(silent.id))
        request["measures"] = silent.measures
        XCTAssertEqual(try passed(), 0, "a host without a text system leaves the runner its letters")
        let host = LoomFunctionHost(libraries: LoomLibraries([]), text: TextSystem(theme: .light))
        request["host"] = Int(try XCTUnwrap(host.id))
        request["measures"] = host.measures
        XCTAssertEqual(try passed(), 1)
        withExtendedLifetime((silent, host)) {}
    }
}

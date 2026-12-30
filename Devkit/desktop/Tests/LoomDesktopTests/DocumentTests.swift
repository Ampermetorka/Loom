#if LOOM_CAPTURE
import Foundation
import LoomCore
import XCTest
@testable import LoomDesktop
@testable import LoomRenderer

final class DocumentTests: XCTestCase {
    private var folder: URL!

    override func setUpWithError() throws {
        folder = try temporaryFolder()
    }

    private func write(_ file: String, _ contents: String) throws {
        try contents.write(to: folder.appendingPathComponent(file), atomically: true, encoding: .utf8)
    }

    private static let recipeCases = ["chat.recipe.loom", "media.recipe.loom", "profile.recipe.loom"]

    private var recipeFolder: URL? {
        let root = (0..<5).reduce(URL(fileURLWithPath: #filePath)) { folder, _ in folder.deletingLastPathComponent() }
        let recipes = root.appendingPathComponent("Sources/LoomCompiler/Docs/recipes")
        return FileManager.default.fileExists(atPath: recipes.path) ? recipes : nil
    }

    func testHeadlessCommandsBelongToTheCompiler() {
        let file = folder.appendingPathComponent("sample.loom").path
        for args in [["--test", file], [file, "--inspect"], [file, "--validate"], [file, "--budget"],
                     [file, "--record"], [file, "--journal", "log.json"], [file, "--profile"], ["--contract-test", file]] {
            XCTAssertThrowsError(try Options(args), args.joined(separator: " "))
            XCTAssertFalse(Options.usage.contains(args.first { $0.hasPrefix("--") } ?? ""))
        }
    }

    func testSizeSlotsKeepTheirValuesUntilTheSizeChanges() throws {
        try write("card.loom", """
        meta widthState = "width"
        meta heightState = "height"
        state width = 600
        state height = 640
        VStack { Rect().frame(width: width / 2, height: 10).id("bar") }
        """)
        let file = folder.appendingPathComponent("card.loom")
        var options = try Options([file.path])
        options.size = CGSize(width: 360, height: 500)
        let document = try Screen.compile(file, prelude: Prelude(nil))
        for keeps in [true, false] {
            let screen = try Screen(options, fixture: Screen.Fixture(document: document, scenario: Scenario(), registry: .standard, libraries: { $0 }, prepare: { _ in }, keepsSizeSlots: keeps))
            func slots(at size: CGSize) -> [Value?] {
                screen.frame(size, scale: 1, time: 0)
                return ["width", "height"].map { screen.runtime.value(of: $0) }
            }
            XCTAssertEqual(slots(at: CGSize(width: 360, height: 500)), keeps ? [.int(600), .int(640)] : [.int(360), .int(500)])
            XCTAssertEqual(try XCTUnwrap(screen.element(withId: "bar")).frame.width, keeps ? 300 : 180)
            XCTAssertEqual(slots(at: CGSize(width: 320, height: 500)), [.int(320), .int(500)])
        }
    }

    func testQueryOptionRules() throws {
        let screen = folder.appendingPathComponent("sample.loom").path

        let query = try Options([screen, "--query", "kind=text", "--width", "320", "--tokens", "500", "--scenario", "dark"])
        XCTAssertEqual(query.screen?.path, screen)
        XCTAssertEqual(query.query, "kind=text")
        XCTAssertEqual(query.width, 320)
        XCTAssertEqual(query.tokens, 500)
        XCTAssertEqual(query.scenario, "dark")
        XCTAssertFalse(query.followsSystem)

        XCTAssertThrowsError(try Options(["--query", "kind=text"]))
        XCTAssertThrowsError(try Options([screen, "--query", "kind=text", "--inset", "8"]))
        XCTAssertThrowsError(try Options([screen, "--tokens", "500"]))
        XCTAssertThrowsError(try Options([screen, "--inset", "8"]))
        XCTAssertThrowsError(try Options([screen, "--width", "320"]))
        XCTAssertThrowsError(try Options([screen, "--query", "kind=text", "--tokens", "0"]))
    }

    func testQueryUsesRealDesktopFontMetrics() throws {
        try write("metrics.loom", """
        VStack(spacing: 8) {
            Text("Illinois hill lilt till it fills").font(size: 15).lineLimit(1).frame(width: 220).id("narrow")
            Text("WWWWWWWWWWWWWWWWWW").font(size: 15).lineLimit(1).frame(width: 220).id("wide")
        }.padding(8)
        """)
        let screen = folder.appendingPathComponent("metrics.loom")

        let queryOptions = try Options([screen.path, "--query", "kind=text and truncated"])
        let queryResult = try DesktopDocumentTests.query(screen, predicate: "kind=text and truncated", options: queryOptions)
        let matches = try XCTUnwrap(queryResult["matches"] as? [[String: Any]])
        let matchedIDs = matches.compactMap { $0["id"] as? String }
        XCTAssertEqual(matchedIDs, ["wide"])
    }

    func testQueryHonorsScenarioAndWidth() throws {
        try write("check.loom", """
        state title = "Initial"
        VStack(spacing: 8) {
            Text(title).color("#FFFFFF").background("#FFFFFF").id("low-contrast")
            Button("Tap") { title = "Tapped" }.frame(width: 16, height: 16).id("tiny")
        }.padding(4)
        """)
        try write("check.mock.json", """
        {"scenarios":{"tapped":{"actions":[{"tap":"tiny"}]}}}
        """)
        let screen = folder.appendingPathComponent("check.loom")

        let queryOptions = try Options([screen.path, "--query", "id=low-contrast", "--scenario", "tapped", "--width", "320"])
        let queryPayload = try DesktopDocumentTests.query(screen, predicate: "id=low-contrast", options: queryOptions)
        let matches = try XCTUnwrap(queryPayload["matches"] as? [[String: Any]])
        XCTAssertEqual(matches.first?["text"] as? String, "Tapped")
    }

    func testRecipesRunThroughQuery() throws {
        guard let recipes = recipeFolder else { return }

        for entry in Self.recipeCases {
            let screen = recipes.appendingPathComponent(entry)
            let queryOptions = try Options([screen.path, "--query", "kind=text"])
            let queryPayload = try DesktopDocumentTests.query(screen, predicate: "kind=text", options: queryOptions)
            XCTAssertGreaterThan(queryPayload["count"] as? Int ?? 0, 0, entry)
        }
    }

    func testPreviewsOptionRules() throws {
        let screen = folder.appendingPathComponent("sample.loom").path
        let out = folder.appendingPathComponent("sheet.png").path
        let contracts = folder.appendingPathComponent("contracts.json").path
        let prelude = folder.appendingPathComponent("prelude.loom").path

        let screenMode = try Options([screen, "--previews", #"[{"theme":"both"}]"#, "--out", out, "--prelude", prelude])
        XCTAssertEqual(screenMode.screen?.path, screen)
        XCTAssertEqual(screenMode.previews, #"[{"theme":"both"}]"#)
        XCTAssertEqual(screenMode.out?.path, out)
        XCTAssertEqual(screenMode.prelude?.path, prelude)
        XCTAssertFalse(screenMode.followsSystem)

        let contractMode = try Options(["--previews", #"[{"theme":"light"}]"#, "--component", "Badge", "--contracts", contracts, "--out", out])
        XCTAssertNil(contractMode.screen)
        XCTAssertEqual(contractMode.component, "Badge")
        XCTAssertEqual(contractMode.contracts?.path, contracts)

        XCTAssertThrowsError(try Options(["--previews", #"[{"theme":"light"}]"#]))
        XCTAssertThrowsError(try Options([screen, "--previews", #"[{"theme":"light"}]"#, "--shot", out]))
        XCTAssertThrowsError(try Options([screen, "--previews", #"[{"theme":"light"}]"#, "--component", "Badge", "--contracts", contracts]))
        XCTAssertThrowsError(try Options(["--previews", #"[{"theme":"light"}]"#, "--component", "Badge"]))
        XCTAssertThrowsError(try Options(["--previews", #"[{"theme":"light"}]"#, "--contracts", contracts]))
        XCTAssertThrowsError(try Options([screen, "--out", out]))
        XCTAssertThrowsError(try Options([screen, "--contracts", contracts]))
    }

    private func pngDimensions(_ data: Data) -> (width: Int, height: Int)? {
        guard data.count >= 24, data.prefix(8) == Data([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) else { return nil }
        func u32(_ offset: Int) -> Int {
            (Int(data[offset]) << 24) | (Int(data[offset + 1]) << 16) | (Int(data[offset + 2]) << 8) | Int(data[offset + 3])
        }
        return (u32(16), u32(20))
    }

    func testPreviewsRendersContactSheetVariantsEditsAndComponentContract() throws {
        try write("card.loom", """
        VStack(spacing: 8) {
            Text("Primary Title").id("title")
            Text("Subtitle body").id("subtitle")
        }.padding(12)
        """)
        let screen = folder.appendingPathComponent("card.loom")
        let out = folder.appendingPathComponent("sheet.png")
        let variants = #"[{"label":"Base","theme":"both","width":300,"height":180},{"label":"Edited","theme":"light","width":300,"height":180,"edits":[{"old":"Primary Title","new":"Updated Title"}]}]"#

        let options = try Options([screen.path, "--previews", variants, "--out", out.path])
        let report = try DesktopDocumentTests.previews(screen, variantsText: variants, options: options)
        XCTAssertEqual(report["png"] as? String, out.path)
        let width = try XCTUnwrap(report["width"] as? Int)
        let height = try XCTUnwrap(report["height"] as? Int)
        let png = try Data(contentsOf: out)
        let dims = try XCTUnwrap(pngDimensions(png))
        XCTAssertEqual(dims.width, width)
        XCTAssertEqual(dims.height, height)

        let entries = try XCTUnwrap(report["variants"] as? [[String: Any]])
        XCTAssertEqual(entries.count, 3)
        XCTAssertEqual((entries[0]["changes"] as? [[String: Any]])?.count, 0)
        XCTAssertFalse((entries[2]["changes"] as? [[String: Any]] ?? []).isEmpty)

        let inlineOptions = try Options([screen.path, "--previews", #"[{"theme":"light","width":240,"height":140}]"#])
        let inline = try DesktopDocumentTests.previews(screen, variantsText: #"[{"theme":"light","width":240,"height":140}]"#, options: inlineOptions)
        let images = try XCTUnwrap(inline["images"] as? [[String: Any]])
        let decoded = try XCTUnwrap(Data(base64Encoded: try XCTUnwrap(images.first?["base64"] as? String)))
        XCTAssertNotNil(pngDimensions(decoded))

        try write("prelude.loom", """
        component Badge(label = "New") {
            Text(label).padding(6).id("badge-label")
        }
        """)
        try write("contracts.json", """
        {
          "Badge": {
            "name": "Badge",
            "family": "test",
            "version": 1,
            "summary": "A badge label",
            "parameters": ["label"],
            "ids": ["badge-label"],
            "sample": "label: \\"Live\\""
          }
        }
        """)
        let prelude = folder.appendingPathComponent("prelude.loom")
        let contracts = folder.appendingPathComponent("contracts.json")
        let contractOut = folder.appendingPathComponent("contract-sheet.png")
        let contractOptions = try Options([
            "--previews", #"[{"theme":"both","width":260,"height":120}]"#,
            "--component", "Badge",
            "--contracts", contracts.path,
            "--prelude", prelude.path,
            "--out", contractOut.path,
        ])
        let contractReport = try DesktopDocumentTests.previews(nil, variantsText: #"[{"theme":"both","width":260,"height":120}]"#, options: contractOptions)
        XCTAssertEqual((contractReport["variants"] as? [[String: Any]])?.count, 2)
        XCTAssertNotNil(pngDimensions(try Data(contentsOf: contractOut)))
    }

    func testPreviewsEnforcesPixelBudgetAndSupportsRecipes() throws {
        try write("tiny.loom", #"Text("Budget")"#)
        let tiny = folder.appendingPathComponent("tiny.loom")
        let hugeVariants = #"[{"width":2000,"height":2000,"scale":3}]"#
        let hugeOptions = try Options([tiny.path, "--previews", hugeVariants])
        XCTAssertThrowsError(try DesktopDocumentTests.previews(tiny, variantsText: hugeVariants, options: hugeOptions))

        guard let recipes = recipeFolder else { return }
        let chat = recipes.appendingPathComponent("chat.recipe.loom")
        let out = folder.appendingPathComponent("chat-sheet.png")
        let variants = #"[{"label":"Default","scenario":"default","theme":"light","width":340,"height":420},{"label":"Reply","scenario":"reply","theme":"dark","width":340,"height":420}]"#
        let options = try Options([chat.path, "--previews", variants, "--out", out.path])
        let report = try DesktopDocumentTests.previews(chat, variantsText: variants, options: options)
        XCTAssertEqual((report["variants"] as? [[String: Any]])?.count, 2)
        let dims = try XCTUnwrap(pngDimensions(try Data(contentsOf: out)))
        XCTAssertEqual(dims.width, report["width"] as? Int)
        XCTAssertEqual(dims.height, report["height"] as? Int)
    }
}
#endif

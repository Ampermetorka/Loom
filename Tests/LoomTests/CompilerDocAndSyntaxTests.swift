import XCTest
import LoomCore
@testable import LoomCompiler

final class CompilerDocAndSyntaxTests: XCTestCase {
    func testAQuestionReadsEachPageOfTheHostOnce() throws {
        let previous = LoomHostProfile.current
        defer { LoomHostProfile.current = previous }
        var reads = 0
        var page = "## Sample\nZzfixture zzfixture\nZZFIXTURE"
        LoomHostProfile.current = LoomHostProfile(name: "Sample", prelude: { nil }, docs: [
            "example": {
                reads += 1
                return page
            }
        ], libraries: { LoomLibraries.standard })
        let missed = try XCTUnwrap(LoomDocs.lookup("grep ZZfixture zzmissing zzfixture"))
        XCTAssertEqual(reads, 1)
        XCTAssertEqual(missed.components(separatedBy: "\n").filter { $0.hasPrefix("- ") }, [
            "- zzfixture: 2 lines; `loomc docs search zzfixture`",
            "- zzmissing: no lines",
            "- zzfixture: 2 lines; `loomc docs search zzfixture`",
        ])
        page = "## Sample\nzzfixture zzmissing"
        XCTAssertTrue(try XCTUnwrap(LoomDocs.lookup("grep zzfixture zzmissing")).contains("example › Sample: zzfixture zzmissing"))
        XCTAssertEqual(reads, 2)
        XCTAssertTrue(LoomDocs.noMatches("zzabsent").hasSuffix(", example."))
        XCTAssertEqual(reads, 2)
        XCTAssertTrue(LoomDocs.noMatches("zzabsent zzfixture").contains("\n- zzfixture: 1 lines;"))
        XCTAssertEqual(reads, 3)
        XCTAssertEqual(LoomDocs.text("example"), page)
        XCTAssertEqual(reads, 4)
    }

    func testAHostWithoutAGuideIsNotAMissingProfile() throws {
        let previous = LoomHostProfile.current
        defer { LoomHostProfile.current = previous }
        LoomHostProfile.current = .engine
        XCTAssertTrue(try XCTUnwrap(LoomDocs.text("prelude")).hasPrefix("No host profile is loaded"))
        LoomHostProfile.current = LoomHostProfile(name: "Shop", prelude: { "component PriceBadge(price: string) { Text(price) }" },
                                                  libraries: { LoomLibraries.standard })
        XCTAssertTrue(try XCTUnwrap(LoomDocs.text("reference")).contains("PriceBadge"))
        XCTAssertTrue(try XCTUnwrap(LoomDocs.text("prelude")).hasPrefix("The loaded host has no guide to its prelude."))
        LoomHostProfile.current = LoomHostProfile(name: "Shop", prelude: { nil }, preludeDocs: { "# Shop" }, libraries: { LoomLibraries.standard })
        XCTAssertEqual(LoomDocs.text("prelude"), "# Shop")
    }

    func testDocCatalogCategoriesForViewsModifiersAndStdlib() {
        let views = Dictionary(uniqueKeysWithValues: LoomDocCatalog.viewEntries.map { ($0.name, $0) })
        XCTAssertEqual(views["VStack"]?.category, "Views · Layout")
        XCTAssertEqual(views["Text"]?.category, "Views · Text")
        XCTAssertTrue(LoomDocCatalog.viewEntries.allSatisfy {
            $0.category == "Views" || $0.category.hasPrefix("Views · ")
        })

        let modifiers = Dictionary(uniqueKeysWithValues: LoomDocCatalog.modifierEntries.map { ($0.name, $0) })
        XCTAssertEqual(modifiers["padding"]?.category, "Modifiers · Layout")
        XCTAssertEqual(modifiers["font"]?.category, "Modifiers · Text")
        XCTAssertTrue(LoomDocCatalog.modifierEntries.allSatisfy {
            $0.category == "Modifiers" || $0.category.hasPrefix("Modifiers · ")
        })

        let stdlibEntries = LoomCompletion.browserSections(source: "", data: LoomCompletionData(), filter: .stdlib).flatMap(\.items)
        let stdlib = Dictionary(uniqueKeysWithValues: stdlibEntries.map { ($0.name, $0) })
        XCTAssertEqual(stdlib["count"]?.category, "Standard Library · Collections")
        XCTAssertEqual(stdlib["str"]?.category, "Standard Library · Strings")
        XCTAssertTrue(stdlibEntries.allSatisfy {
            $0.category == "Standard Library" || $0.category.hasPrefix("Standard Library · ")
        })
    }
}

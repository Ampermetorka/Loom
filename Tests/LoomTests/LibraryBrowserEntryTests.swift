import LoomCore
import XCTest
@testable import LoomCompiler

final class LibraryBrowserEntryTests: XCTestCase {
    func testModuleEntriesSkipImportsInOtherTabs() {
        let source = "import sample from \"./sample.loom\"\nText(\"unfinished"
        var reads = 0
        var module = "func initial() = 0"
        var data = LoomCompletionData()
        data.enableDocumentSymbolCaching()
        data.moduleResolver = { path, _ in
            reads += 1
            return LoomModuleSource(id: path, text: module)
        }
        var search = LoomBrowserSearch()
        func sections(_ query: String) -> [LoomBrowserSection] {
            LoomCompletion.browserSections(source: source, data: data, query: query, filter: .all, search: &search)
        }
        let first = sections("initial")
        XCTAssertTrue(first.flatMap(\.items).map(\.qualifiedName).contains("sample.initial"))
        XCTAssertEqual(sections("initial"), first)
        XCTAssertEqual(reads, 2)
        _ = LoomCompletion.browserSections(source: source, data: data, filter: .views)
        XCTAssertEqual(reads, 2)

        module = "func changed() = 0"
        XCTAssertFalse(sections("initial").flatMap(\.items).map(\.qualifiedName).contains("sample.initial"))
        XCTAssertEqual(sections("changed").first { $0.title == "Imported Modules" }?.items.map(\.qualifiedName), ["sample.changed"])
        let refreshed = LoomCompletion.browserSections(source: source, data: data)
        let entries = refreshed.first { $0.title == "Imported Modules" }?.items
        XCTAssertEqual(entries?.map(\.qualifiedName), ["sample.changed"])
        XCTAssertEqual(reads, 5)
    }

    func testDocumentQueriesNormalizeAndRefreshRows() {
        var search = LoomBrowserSearch()
        let data = LoomCompletionData()
        func names(_ query: String) -> [String] {
            let source = "state probeLeft = 1\nstate probeRight = 2\nText(probeLeft)"
            let sections = LoomCompletion.browserSections(source: source, data: data, query: query, filter: .all, search: &search)
            return sections.flatMap(\.items).map(\.qualifiedName)
        }
        XCTAssertEqual(names("probe"), ["probeLeft", "probeRight"])
        XCTAssertEqual(names("PROBE "), ["probeLeft", "probeRight"])
        XCTAssertEqual(names("probeL"), ["probeLeft"])
        XCTAssertEqual(names("probeR"), ["probeRight"])
    }

    func testScopedIndexRefreshesWhenLibrariesChange() {
        let source = "import sample\nText(\"Example\")"
        let original = LoomLibrary(name: "sample", summary: "Sample library", functions: [LoomFunction("group.publicCall", ["label"], returnType: "string", summary: "Public entry")])
        let replacement = LoomLibrary(name: "sample", summary: "Sample library", functions: [LoomFunction("next", summary: "New direct entry")])
        var data = LoomCompletionData(libraries: [original], trust: .app)
        data.indexScope = LoomCompletionScope()
        let plain = LoomCompletion.browserSections(source: "Text(\"Example\")", data: data, filter: .libraries)
        let imported = LoomCompletion.browserSections(source: source, data: data, filter: .libraries)
        XCTAssertEqual(plain.count, 1)
        XCTAssertEqual(plain.first?.libraryName, "sample")
        XCTAssertEqual(plain.first?.imported, false)
        XCTAssertEqual(plain.first?.items.map(\.qualifiedName), ["sample.group.publicCall"])
        XCTAssertEqual(imported.first?.title, "sample · group")
        XCTAssertEqual(imported.first?.imported, true)
        XCTAssertEqual(imported.first?.items, plain.first?.items)
        data.libraries = [replacement]
        let updated = LoomCompletion.browserSections(source: source, data: data, filter: .libraries)
        XCTAssertEqual(updated.flatMap(\.items), replacement.functions.map { LoomDocCatalog.entry(for: $0, library: replacement) })
        XCTAssertEqual(updated.first?.title, "sample")
    }
}

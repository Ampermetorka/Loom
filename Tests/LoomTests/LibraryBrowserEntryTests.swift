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
        let first = LoomCompletion.browserSections(source: source, data: data, query: "initial")
        XCTAssertTrue(first.flatMap(\.items).map(\.qualifiedName).contains("sample.initial"))
        _ = LoomCompletion.browserSections(source: source, data: data, filter: .views)
        XCTAssertEqual(reads, 1)

        module = "func changed() = 0"
        let refreshed = LoomCompletion.browserSections(source: source, data: data)
        let entries = refreshed.first { $0.title == "Imported Modules" }?.items
        XCTAssertEqual(entries?.map(\.qualifiedName), ["sample.changed"])
        XCTAssertEqual(reads, 2)
    }

    func testScopedIndexRefreshesWhenLibrariesChange() {
        let source = "import sample\nText(\"Example\")"
        let original = LoomLibrary(name: "sample", summary: "Sample library", functions: [LoomFunction("group.publicCall", ["label"], returnType: "string", summary: "Public entry")])
        let replacement = LoomLibrary(name: "sample", summary: "Sample library", functions: [LoomFunction("next", summary: "New direct entry")])
        var data = LoomCompletionData(libraries: [original], trust: .app)
        data.indexScope = LoomCompletionScope()
        XCTAssertEqual(LoomCompletion.browserSections(source: source, data: data, filter: .libraries).first?.title, "sample · group")
        data.libraries = [replacement]
        let updated = LoomCompletion.browserSections(source: source, data: data, filter: .libraries)
        XCTAssertEqual(updated.flatMap(\.items), replacement.functions.map { LoomDocCatalog.entry(for: $0, library: replacement) })
        XCTAssertEqual(updated.first?.title, "sample")
    }
}

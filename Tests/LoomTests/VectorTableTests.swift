import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class VectorTableTests: XCTestCase {
    private func vector(_ body: String, size: Int = 20) throws -> LoomVector {
        try LoomSVG.compile("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"\(size)\" height=\"\(size)\" viewBox=\"0 0 \(size) \(size)\">\(body)</svg>").vector
    }

    func testTableRoundTripsNamedVectors() throws {
        let check = try vector("<path d=\"M2 10l5 5 11-11\" fill=\"none\" stroke=\"#000\" stroke-width=\"2\"/>")
        let dot = try vector("<circle cx=\"6\" cy=\"6\" r=\"4\" fill=\"#ff0000\"/>", size: 12)
        let bytes = try LoomVectorTable.encode([("Icon_Check", check), ("dot.small-1", dot)])
        let table = try LoomVectorTable(bytes: bytes)
        XCTAssertEqual(table.names, ["Icon_Check", "dot.small-1"])
        XCTAssertTrue(table.contains("Icon_Check"))
        XCTAssertFalse(table.contains("Icon_Missing"))
        XCTAssertEqual(table.vector(named: "Icon_Check"), check)
        XCTAssertEqual(table.vector(named: "dot.small-1")?.size, CGSize(width: 12, height: 12))
        XCTAssertNil(table.vector(named: "Icon_Missing"))
    }

    func testTableKeepsEachEntrysScaling() throws {
        let v = try vector("<rect width=\"4\" height=\"4\"/>")
        let bytes = try LoomVectorTable.encode([LoomVectorTable.Entry(name: "drawn", vector: v), LoomVectorTable.Entry(name: "bitmap", vector: v, scaling: .raster)])
        let table = try LoomVectorTable(bytes: bytes)
        XCTAssertEqual(table.scaling(named: "drawn"), .vector)
        XCTAssertEqual(table.scaling(named: "bitmap"), .raster)
        XCTAssertNil(table.scaling(named: "missing"))
    }

    func testScalingComesFromTheRootElement() {
        XCTAssertEqual(LoomVectorTable.scaling(ofSVG: "<svg width=\"4\" height=\"4\"></svg>"), .vector)
        XCTAssertEqual(LoomVectorTable.scaling(ofSVG: "<svg data-loom-scaling=\"raster\" width=\"4\"></svg>"), .raster)
        XCTAssertNil(LoomVectorTable.scaling(ofSVG: "<svg data-loom-scaling=\"bitmap\"></svg>"))
    }

    func testTableDecodesEachVectorOnce() throws {
        let table = try LoomVectorTable(bytes: LoomVectorTable.encode([("a", vector("<rect width=\"4\" height=\"4\"/>"))]))
        let first = try XCTUnwrap(table.vector(named: "a"))
        XCTAssertTrue(first === table.vector(named: "a"))
    }

    func testEncodeRefusalNamesTheFault() throws {
        let v = try vector("<rect width=\"4\" height=\"4\"/>")
        XCTAssertTrue(LoomVectorTable.isValidName("a"))
        XCTAssertFalse(LoomVectorTable.isValidName("../a"))
        XCTAssertThrowsError(try LoomVectorTable.encode([("../a", v)])) {
            XCTAssertEqual(($0 as? LoomVectorTable.FormatError)?.description, "bad vector name ../a")
        }
        let entries = Array(repeating: LoomVectorTable.Entry(name: "a", vector: v), count: LoomVectorTable.maxEntries + 1)
        XCTAssertThrowsError(try LoomVectorTable.encode(entries)) {
            XCTAssertEqual(($0 as? LoomVectorTable.FormatError)?.description, "more than 16384 vectors")
        }
    }

    func testDamagedTableNamesTheFault() throws {
        let v = try vector("<rect width=\"4\" height=\"4\"/>")
        let good = try LoomVectorTable.encode([("a", v), ("b", v)])
        XCTAssertThrowsError(try LoomVectorTable(bytes: Array(good.dropLast()))) {
            XCTAssertEqual(($0 as? LoomVectorTable.FormatError)?.description, "truncated vector b")
        }
        XCTAssertThrowsError(try LoomVectorTable(bytes: [])) {
            XCTAssertEqual(($0 as? LoomVectorTable.FormatError)?.description, "not a vector table")
        }
        let empty = try LoomVectorTable.encode([LoomVectorTable.Entry]())
        XCTAssertEqual(try LoomVectorTable(bytes: empty).names, [])
    }

    func testCorruptVectorBodyDecodesToNil() throws {
        let v = try vector("<rect width=\"4\" height=\"4\"/>")
        var bytes = try LoomVectorTable.encode([("a", v)])
        let body = bytes.count - v.encoded().count
        for i in body..<min(bytes.count, body + 12) { bytes[i] = 0xff }
        let table = try LoomVectorTable(bytes: bytes)
        XCTAssertTrue(table.contains("a"))
        XCTAssertNil(table.vector(named: "a"))
        XCTAssertNil(table.vector(named: "a"))
    }
}

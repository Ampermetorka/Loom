import LoomCompiler
import XCTest
@testable import LoomCore

final class ValueAndGameValuesTests: XCTestCase {
    func testWholeDoublesPrintWithoutAFractionUpToTheIntegerRange() {
        XCTAssertEqual(Value.double(999_999_500_000_000).text, "999999500000000")
        XCTAssertEqual(Value.double(1_000_000_500_000_000).text, "1000000500000000")
        XCTAssertEqual(Value.double(-1_500_000_500_000_000).text, "-1500000500000000")
        XCTAssertEqual(Value.double(12_000_000_500_000_000).text, "12000000500000000")
        XCTAssertEqual(Value.double(9_007_199_254_740_992).text, "9007199254740992")
        XCTAssertEqual(Value.double(1e18).text, "1000000000000000000")
        XCTAssertEqual(Value.double(1e19).text, "1e+19")
        XCTAssertEqual(Value.double(-1e19).text, "-1e+19")
        XCTAssertEqual(Value.double(1.5).text, "1.5")
        XCTAssertEqual(Value.double(40).text, "40")
    }

    func testValueAsDoubleCoversNumericBoolStringAndNonFiniteCases() {
        XCTAssertEqual(Value.int(42).asDouble, 42.0)
        XCTAssertEqual(Value.double(-3.5).asDouble, -3.5)
        XCTAssertEqual(Value.bool(true).asDouble, 1.0)
        XCTAssertEqual(Value.bool(false).asDouble, 0.0)
        XCTAssertEqual(Value.string("12.25").asDouble, 12.25)
        XCTAssertNil(Value.string("abc").asDouble)
        XCTAssertNil(Value.null.asDouble)
        XCTAssertNil(Value.list([]).asDouble)
        XCTAssertNil(Value.record([:]).asDouble)
        XCTAssertEqual(Value.double(.nan).asDouble?.isNaN, true)
        XCTAssertEqual(Value.double(.infinity).asDouble, .infinity)
        XCTAssertEqual(Value.double(-.infinity).asDouble, -.infinity)
        XCTAssertEqual(Value.string("nan").asDouble?.isNaN, true)
        XCTAssertEqual(Value.string("inf").asDouble, .infinity)
    }

    func testGameValuesTilemapRoundTripSortsTileIdsAndClampsFloats() throws {
        let values: [Value?] = [.double(2e8), .double(-2e8), .double(.nan), .double(.infinity), nil, .string("4.5")]
        XCTAssertEqual(values.map { $0?.clampedFloat(in: -1e7...1e7) ?? 7 }, [1e7, -1e7, 7, 7, 7, 4.5])
        let source = #"""
        tilemap m(tiled: """
        {"width":2,"height":2,"tilewidth":16,"tileheight":16,
         "layers":[{"type":"tilelayer","name":"ground","data":[1,2,0,5],"opacity":0.75,"offsetx":1,"offsety":2},
                   {"type":"objectgroup","objects":[{"id":3,"name":"spawn","type":"player","x":10,"y":20,"width":16,"height":16,"properties":[{"name":"role","value":"hero"}]}]}],
         "tilesets":[{"firstgid":1,"image":"sheet.png","imagewidth":64,"imageheight":64,"tilewidth":16,"tileheight":16,"columns":4,"tilecount":16,
                      "tiles":[{"id":9,"type":"solid","properties":[{"name":"trigger","value":"exit"}]},
                               {"id":2,"type":"oneWay","objectgroup":{"objects":[{"polygon":[{"x":0,"y":0},{"x":16,"y":0},{"x":16,"y":16}]}]}},
                               {"id":5,"properties":[{"name":"trigger","value":"coin"}]}]}]}
        """)
        Tilemap("m")
        """#
        let prop = try XCTUnwrap(LoomCompiler.compile(source).nodes.flatMap(\.props).first { $0.key == .game })
        guard case let .constant(.record(game)) = prop.value else { return XCTFail("expected tilemap") }
        let map = try LoomRecordFields(game["map"])
        XCTAssertEqual(try LoomRecordFields.integer(map.value("w")), 2)
        XCTAssertEqual(try LoomRecordFields.integer(map.value("h")), 2)
        let sets = try map.list("tilesets") { try LoomRecordFields($0) }
        XCTAssertEqual(sets.count, 1)
        let tiles = try XCTUnwrap(sets.first).list("tiles") { try XCTUnwrap($0.asList) }
        XCTAssertEqual(tiles.compactMap { $0.first?.asInt }, [2, 5, 9])
        XCTAssertEqual(tiles.last?[2].asString, "exit")
        XCTAssertEqual(tiles.first?[3].asList?.count, 1)
        let layers = try map.list("layers") { try LoomRecordFields($0) }
        XCTAssertEqual(layers.count, 1)
        XCTAssertEqual(try XCTUnwrap(layers.first).text("gids"), "AQEBAgEAAQU=")
        let objects = try map.list("objects") { try LoomRecordFields($0) }
        XCTAssertEqual(try LoomRecordFields(objects.first?["props"]).text("role"), "hero")
    }

    func testValueAndArrayFiniteNumericHelpers() {
        let args: [Value] = [
            .int(10),
            .double(2.5),
            .string("-5000000"),
            .bool(true),
            .double(.nan),
            .double(.infinity),
            .double(-.infinity),
            .string("invalid"),
            .null
        ]

        XCTAssertEqual(args.finiteDouble(at: 0), 10.0)
        XCTAssertEqual(args[1].asFiniteFloat, 2.5)
        XCTAssertEqual(args[2].clampedFloat(in: -1e6...1e6), -1e6)
        XCTAssertEqual(args[0].clampedFloat(in: 1...8), 8)
        XCTAssertEqual(args[3].clampedFloat(in: 2...5), 2)
        XCTAssertNil(args.finiteDouble(at: 4))
        XCTAssertNil(args[5].asFiniteFloat)
        XCTAssertNil(args[6].clampedFloat(in: -1e6...1e6))
        XCTAssertNil(args[7].asFiniteFloat)
        XCTAssertNil(args[8].asFiniteFloat)
        XCTAssertNil(args.finiteDouble(at: -1))
        XCTAssertNil(args.finiteDouble(at: args.count))
    }

    func testFiniteFloatRejectsOverflowAfterNarrowing() {
        let maximum = Double(Float.greatestFiniteMagnitude)
        let args: [Value] = [.double(maximum), .double(-maximum), .double(1e100), .double(-1e100), .string("1e100"), .string("-1e100")]
        XCTAssertEqual(args[0].asFiniteFloat, Float.greatestFiniteMagnitude)
        XCTAssertEqual(args[1].asFiniteFloat, -Float.greatestFiniteMagnitude)
        for value in args.dropFirst(2) {
            XCTAssertNotNil(value.asFiniteDouble)
            XCTAssertNil(value.asFiniteFloat)
        }
        XCTAssertEqual(args[2].clampedFloat(in: -1e6...1e6), 1e6)
        XCTAssertEqual(args[3].clampedFloat(in: -1e6...1e6), -1e6)
    }
}

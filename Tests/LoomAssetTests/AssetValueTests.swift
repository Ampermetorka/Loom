import Foundation
import LoomAssetCore
import LoomAssetWire
import XCTest

final class AssetValueTests: XCTestCase {
    func testWidgetJSONGoldenAndNonzeroStartReply() throws {
        let input = Data(#"{"title":"Hi 🐈","n":3,"options":[true,null,2.5,{"":false}]}"#.utf8)
        let expected: LoomAssetValue = .record([
            "title": .string("Hi 🐈"),
            "n": .int(3),
            "options": .list([.bool(true), .null, .double(2.5), .record(["": .bool(false)])])
        ])
        let value = try LoomAssetJSONParser.parse(input, limits: .widgetState, requiresRecord: true)
        XCTAssertEqual(value, expected)
        let reply = try LoomAssetValuePayload.encode(value, limits: .widgetState)
        let sliced = (Data([4, 5, 6]) + reply + Data([7])).dropFirst(3).dropLast()
        XCTAssertEqual(try LoomAssetValuePayload.decode(sliced, limits: .widgetState), expected)
        XCTAssertEqual(try LoomAssetValuePayload.encode(expected, limits: .widgetState), reply)
    }

    func testReplyLayoutAndEveryDamagedWord() throws {
        let value: LoomAssetValue = .record(["b": .list([.int(-2), .string("é")]), "a": .double(1.5), "c": .null])
        let header: [UInt32] = [0x3156_414c, 6, 5, 5]
        let nodes: [UInt32] = [4, 0, 0, 0, 0x3ff8_0000, 3, 0, 0, 0xffff_fffe, 0xffff_ffff, 5, 0, 2, 0, 0, 6, 0, 2, 0, 0, 0, 0, 0, 0, 0, 7, 2, 3, 0, 0]
        let edges: [UInt32] = [1, 0, 0, 2, 0, 0, 0, 2, 1, 3, 3, 1, 4, 4, 1]
        let words = header + nodes + edges
        func reply(_ words: [UInt32], _ text: [UInt8]) -> Data {
            Data([7]) + words.flatMap { word in (0..<4).map { UInt8(truncatingIfNeeded: word >> ($0 * 8)) } } + text
        }
        let text = Array("éabc".utf8)
        XCTAssertEqual(try LoomAssetValuePayload.encode(value, limits: .json), reply(words, text).dropFirst())
        XCTAssertEqual(try LoomAssetValuePayload.decode(reply(words, text).dropFirst(), limits: .json), value)
        let free = [7, 8, 12, 13, 24]
        for index in words.indices where !free.contains(index) {
            var damaged = words
            damaged[index] ^= 1
            XCTAssertThrowsError(try LoomAssetValuePayload.decode(reply(damaged, text).dropFirst(), limits: .json), "word \(index)")
        }
        for index in 0..<2 {
            var damaged = text
            damaged[index] = 0xff
            XCTAssertThrowsError(try LoomAssetValuePayload.decode(reply(words, damaged).dropFirst(), limits: .json), "byte \(index)")
        }
        let unused = reply([0x3156_414c, 2, 0, 0] + [UInt32](repeating: 0, count: 10), [])
        XCTAssertThrowsError(try LoomAssetValuePayload.decode(unused.dropFirst(), limits: .json))
    }

    func testReaderRejectsAliasExpansionAndTrailingBytes() throws {
        let reply = try LoomAssetValuePayload.encode(.list([.int(1), .int(2)]), limits: .json)
        var alias = reply
        let secondEdge = 16 + 3 * 20 + 12
        alias[secondEdge] = 0
        XCTAssertThrowsError(try LoomAssetValuePayload.decode(alias, limits: .json))
        XCTAssertThrowsError(try LoomAssetValuePayload.decode(reply + Data([0]), limits: .json))
        XCTAssertThrowsError(try LoomAssetValuePayload.encode(.double(.nan), limits: .json))
        for length in 0..<reply.count {
            XCTAssertThrowsError(try LoomAssetValuePayload.decode(reply.prefix(length), limits: .json))
        }
    }

    func testDictatorKeepsTheStorageOfALocalWidget() throws {
        let storage: LoomAssetValue = .record(["draft": .string(String(repeating: "x", count: 100_000))])
        XCTAssertEqual(try LoomAssetValuePayload.decode(LoomAssetValuePayload.encode(storage, limits: .localWidgetStorage), limits: .localWidgetStorage), storage)
    }

    func testFlatReplyMutationFuzz() throws {
        let json = Data(#"{"a":["🌦️",0,0.5,true,null],"nested":{"one":[2,3],"two":[]}}"#.utf8)
        let value = try LoomAssetJSONParser.parse(json, limits: .json, requiresRecord: false)
        let reply = try LoomAssetValuePayload.encode(value, limits: .json)
        var seed: UInt64 = 0x251f_e9dc_b722_783a
        for index in 0..<8192 {
            seed ^= seed << 13
            seed ^= seed >> 7
            seed ^= seed << 17
            if let decoded = try? LoomAssetValuePayload.decode(mutate(reply, seed: seed, mode: index % 3), limits: .json) {
                XCTAssertEqual(try LoomAssetValuePayload.decode(LoomAssetValuePayload.encode(decoded, limits: .json), limits: .json), decoded)
            }
        }
    }

    func testStringsKeepALeadingByteOrderMark() throws {
        let marked: LoomAssetValue = .record(["a": .int(1), "\u{feff}a": .string("\u{feff}hello")])
        XCTAssertEqual(try LoomAssetValuePayload.decode(LoomAssetValuePayload.encode(marked, limits: .json), limits: .json), marked)
    }

    func testStoreBlobHoldsSeveralLongLists() throws {
        let list = Data([6, 0xe0, 0xd4, 3]) + Data(count: 60_000)
        let blob = Data("LST1".utf8) + Data([2, 1, 97]) + list + Data([1, 98]) + list
        let nulls = LoomAssetValue.list(Array(repeating: .null, count: 60_000))
        let value: LoomAssetValue = .record(["a": nulls, "b": nulls])
        let operation = LoomAssetServiceInterface.Operation.storeBlob
        let request = try XCTUnwrap(LoomAssetWireMessage.encodeRequest(blob, operation: operation))
        let answer = try XCTUnwrap(LoomAssetProcessor.answer(request))
        XCTAssertEqual(LoomAssetWireMessage.decodeReply(answer, expectedOperation: operation), .success(.value(value)))
        let reply = try XCTUnwrap(LoomAssetEnvelope.decode(answer)).body
        XCTAssertEqual(reply, try LoomAssetValuePayload.encode(value, limits: .storeBlob))
        XCTAssertLessThanOrEqual(reply.count, operation.replyBytes(forInput: blob.count))
        XCTAssertEqual(operation.replyBytes(forInput: operation.maxInputBytes), operation.maxReplyBytes)
        let ordinary = 200_000
        XCTAssertLessThanOrEqual(LoomAssetServiceInterface.maxRequests * (ordinary + operation.replyBytes(forInput: ordinary)),
                                 LoomAssetServiceInterface.maxPendingBytes)
    }

    func testEveryLimitIsKnownToTheCrate() throws {
        let all: [LoomAssetValuePayload.Limits] = [.json, .pluginMetadata, .storeRegistry, .storeBlob, .widgetState, .widgetCallback,
                                                    .widgetRenderMessage, .localWidgetStorage]
        for limits in all {
            let full = LoomAssetValue.list(Array(repeating: .null, count: limits.nodes - 1))
            XCTAssertEqual(try LoomAssetValuePayload.decode(LoomAssetValuePayload.encode(full, limits: limits), limits: limits), full)
        }
    }

    private func mutate(_ source: Data, seed: UInt64, mode: Int) -> Data {
        var bytes = Data([7, 8, 9]) + source
        let position = 3 + Int(seed % UInt64(source.count))
        switch mode {
        case 0: bytes[position] ^= UInt8(truncatingIfNeeded: seed >> 32)
        case 1: bytes.removeSubrange(position..<bytes.count)
        default: bytes.insert(UInt8(truncatingIfNeeded: seed >> 32), at: position)
        }
        return bytes.dropFirst(3)
    }
}

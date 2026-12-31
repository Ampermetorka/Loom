import Foundation
import LoomAssetCore
import LoomAssetWire
import XCTest

final class AssetArchiveTests: XCTestCase {
    private let archive = Data(base64Encoded: "UEsDBBQAAAAIAAAAIlA5wx6vDgAAAAwAAAALAAAAcGx1Z2luLmpzb26rVkrLL8pNLFGyMqwFAFBLAwQUAAAACAAAACJQ6Pbr6w8AAAANAAAAEwAAAGRvY3VtZW50cy9tYWluLmxvb20LSa0o0VDySM3JyVfSBABQSwECFAMUAAAACAAAACJQOcMerw4AAAAMAAAACwAAAAAAAAAAAAAAgAEAAAAAcGx1Z2luLmpzb25QSwECFAMUAAAACAAAACJQ6Pbr6w8AAAANAAAAEwAAAAAAAAAAAAAAgAE3AAAAZG9jdW1lbnRzL21haW4ubG9vbVBLBQYAAAAAAgACAHoAAAB3AAAAAAA=")!
    private let files = [
        "plugin.json": Data(#"{"format":1}"#.utf8),
        "documents/main.loom": Data(#"Text("Hello")"#.utf8)
    ]

    func testDeflatedArchiveAndLegacyInstalledPackage() throws {
        let framed = Data([7, 8, 9]) + archive + Data([10])
        XCTAssertEqual(try LoomAssetArchiveParser.files(framed.dropFirst(3).dropLast()), files)
        let old = try PropertyListSerialization.data(fromPropertyList: ["files": files], format: .binary, options: 0)
        XCTAssertEqual(try LoomAssetArchiveParser.installedFiles(old), files)
        let reply = try LoomAssetArchivePayload.encode(files)
        XCTAssertEqual(try LoomAssetArchivePayload.decode((Data([0, 0, 0]) + reply).dropFirst(3)), files)
    }

    func testIndependentDecoderRejectsDuplicatePathsAndTrailingBytes() throws {
        let payload = try LoomAssetArchivePayload.encode(["assets/x.png": Data([1])])
        var duplicate = payload
        duplicate[4] = 2
        duplicate.append(payload.dropFirst(8))
        XCTAssertThrowsError(try LoomAssetArchivePayload.decode(duplicate))
        XCTAssertThrowsError(try LoomAssetArchivePayload.decode(payload + Data([0])))
        XCTAssertThrowsError(try LoomAssetArchivePayload.encode(["assets/X.png": Data(), "assets/x.png": Data()]))
        XCTAssertThrowsError(try LoomAssetArchivePayload.encode(["signature.json": Data(count: 32 * 1024 + 1)]))
        for length in 0..<payload.count {
            XCTAssertThrowsError(try LoomAssetArchivePayload.decode(payload.prefix(length)))
        }
    }

    func testPluginPackageBoundsAreDoubled() throws {
        XCTAssertEqual(LoomAssetArchivePayload.maximumSourceBytes, 128 << 10)
        XCTAssertEqual(LoomAssetArchivePayload.maximumInputBytes, 16 << 20)
        XCTAssertNoThrow(try LoomAssetArchivePayload.encode(["documents/main.loom": Data(count: 128 << 10), "l10n/ru.json": Data(count: 128 << 10)]))
        XCTAssertThrowsError(try LoomAssetArchivePayload.encode(["documents/main.loom": Data(count: (128 << 10) + 1)]))
        XCTAssertNoThrow(try LoomAssetArchivePayload.encode(["assets/a.bin": Data(count: (16 << 20) - 1), "plugin.json": Data([1])]))
        XCTAssertThrowsError(try LoomAssetArchivePayload.encode(["assets/a.bin": Data(count: 16 << 20), "plugin.json": Data([1])]))
        let installed = LoomAssetServiceInterface.Operation.installedPackage
        XCTAssertEqual(installed.maxInputBytes, 32 << 20)
        XCTAssertLessThanOrEqual(installed.maxInputBytes + installed.maxReplyBytes, LoomAssetServiceInterface.maxPendingBytes)
        let archive = LoomAssetServiceInterface.Operation.archive
        XCTAssertLessThanOrEqual(archive.maxInputBytes + archive.maxReplyBytes, LoomAssetServiceInterface.maxPendingBytes)
    }

    func testMutationFuzzIndependentReplyDecoder() throws {
        let payload = try LoomAssetArchivePayload.encode(files)
        var seed: UInt64 = 0xa03f_98e2_5d09_7412
        var succeeded = 0
        var refused = 0
        for iteration in 0..<8192 {
            let input = mutate(payload, iteration: iteration, seed: &seed)
            do {
                let files = try LoomAssetArchivePayload.decode(input)
                XCTAssertEqual(try LoomAssetArchivePayload.encode(files), input)
                succeeded += 1
            } catch {
                refused += 1
            }
        }
        XCTAssertGreaterThan(succeeded, 0)
        XCTAssertGreaterThan(refused, 0)
    }

    private func mutate(_ bytes: Data, iteration: Int, seed: inout UInt64) -> Data {
        seed ^= seed << 13
        seed ^= seed >> 7
        seed ^= seed << 17
        var input = Data([1, 2, 3]) + bytes
        let index = 3 + Int(seed % UInt64(bytes.count))
        switch iteration % 6 {
        case 0: return input.dropFirst(3)
        case 1: input = input.prefix(index)
        case 2: input.append(UInt8(truncatingIfNeeded: seed))
        case 3: input[index] = UInt8(truncatingIfNeeded: seed >> 8)
        case 4: input[index] ^= 1 << Int(seed & 7)
        default: input.remove(at: index)
        }
        return input.dropFirst(3)
    }
}

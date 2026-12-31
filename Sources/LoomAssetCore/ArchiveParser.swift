import CLoomBridge
import Foundation
import LoomAssetWire
import LoomBridge

public enum LoomAssetArchiveParser {
    public static func files(_ input: Data) throws -> [String: Data] {
        try LoomAssetArchivePayload.decode(payload(input))
    }

    static func payload(_ input: Data) throws -> Data {
        let bytes = [UInt8](input)
        return Data(try loom_asset_values_archive(bytes, bytes.count).bytes())
    }

    public static func installedFiles(_ data: Data) throws -> [String: Data] {
        guard data.count <= LoomAssetServiceInterface.Operation.installedPackage.maxInputBytes,
              let package = try PropertyListSerialization.propertyList(from: data, options: [], format: nil) as? [String: Any],
              let files = package["files"] as? [String: Data] else {
            throw LoomAssetArchivePayload.Failure.malformed
        }
        return files
    }
}

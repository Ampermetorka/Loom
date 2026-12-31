import Foundation
import LoomAssetWire
import LoomBridge

public enum LoomAssetArchiveParser {
    public static func files(_ input: Data) throws -> [String: Data] {
        guard let request = LoomAssetWireMessage.encodeRequest(input, operation: .archive),
              let reply = LoomAssetProcessor.answer(request),
              case let .success(.files(files))? = LoomAssetWireMessage.decodeReply(reply, expectedOperation: .archive) else {
            throw LoomBridgeError.refused
        }
        return files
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

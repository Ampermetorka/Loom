import CLoomBridge
import Foundation
import LoomAssetWire
import LoomBridge

public enum LoomAssetProcessor {
    public static func answer(_ requestData: Data) -> Data? {
        guard let request = LoomAssetWireMessage.decodeRequest(requestData) else { return nil }
        let reply: Data? = switch request.operation {
        case .installedPackage, .localization:
            (try? autoreleasepool { try propertyList(request.input, operation: request.operation) }).flatMap {
                LoomAssetEnvelope(kind: .reply, operation: request.operation, requestId: request.requestId,
                                  generation: request.generation, body: $0)?.encode()
            }
        case .archive, .json, .widgetState, .storeRegistry, .storeBlob, .pluginMetadata, .widgetCallback:
            answered(requestData)
        }
        return reply ?? LoomAssetWireMessage.encodeFailureReply(.malformed, operation: request.operation, requestId: request.requestId,
                                                                generation: request.generation)
    }

    private static func answered(_ requestData: Data) -> Data? {
        let bytes = [UInt8](requestData)
        return (try? loom_asset_answer(bytes, bytes.count).bytes()).map { Data($0) }
    }

    private static func propertyList(_ input: Data, operation: LoomAssetServiceInterface.Operation) throws -> Data {
        if operation == .localization { return try localization(input) }
        return try LoomAssetArchivePayload.encode(LoomAssetArchiveParser.installedFiles(input))
    }

    package static func localization(_ input: Data) throws -> Data {
        let limits = LoomAssetValuePayload.Limits.storeRegistry
        guard !input.isEmpty, input.count <= limits.inputBytes,
              let strings = try PropertyListSerialization.propertyList(from: input, options: [], format: nil) as? [String: String],
              strings.count < limits.nodes else { throw LoomAssetValuePayload.Failure.malformed }
        return try LoomAssetValuePayload.encode(.record(strings.mapValues(LoomAssetValue.string)), limits: limits)
    }
}

#if !canImport(ObjectiveC)
private func autoreleasepool<Result>(invoking body: () throws -> Result) rethrows -> Result {
    try body()
}
#endif

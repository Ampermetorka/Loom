import CLoomBridge
import Foundation
import LoomAssetWire
import LoomBridge

public enum LoomAssetProcessor {
    public static func answer(_ requestData: Data) -> Data? {
        guard let request = LoomAssetWireMessage.decodeRequest(requestData) else { return nil }
        let payload = try? autoreleasepool { try payload(request.input, operation: request.operation) }
        return payload.flatMap {
            LoomAssetEnvelope(kind: .reply, operation: request.operation, requestId: request.requestId,
                              generation: request.generation, body: $0)?.encode()
        } ?? LoomAssetWireMessage.encodeFailureReply(.malformed, operation: request.operation, requestId: request.requestId,
                                                     generation: request.generation)
    }

    private static func payload(_ input: Data, operation: LoomAssetServiceInterface.Operation) throws -> Data {
        switch operation {
        case .archive:
            return try LoomAssetArchiveParser.payload(input)
        case .installedPackage:
            return try LoomAssetArchivePayload.encode(LoomAssetArchiveParser.installedFiles(input))
        case .json, .widgetState, .pluginMetadata, .widgetCallback:
            guard let limits = operation.valueLimits else { throw LoomAssetValuePayload.Failure.malformed }
            return try LoomAssetJSONParser.payload(input, limits: limits, requiresRecord: operation == .widgetState || operation == .widgetCallback,
                                                   uniqueKeys: operation == .pluginMetadata)
        case .storeRegistry, .storeBlob:
            guard let limits = operation.valueLimits else { throw LoomAssetValuePayload.Failure.malformed }
            let bytes = [UInt8](input)
            return Data(try loom_asset_values_store(bytes, bytes.count, limits.bridged, operation == .storeBlob).bytes())
        case .localization:
            return try localization(input)
        }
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

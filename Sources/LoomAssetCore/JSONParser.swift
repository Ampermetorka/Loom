import CLoomBridge
import Foundation
import LoomAssetWire
import LoomBridge

public enum LoomAssetJSONParser {
    public static func parse(_ data: Data, limits: LoomAssetValuePayload.Limits, requiresRecord: Bool,
                             uniqueKeys: Bool = false) throws -> LoomAssetValue {
        let bytes = [UInt8](data)
        let payload = Data(try loom_asset_values_json(bytes, bytes.count, limits.bridged, requiresRecord, uniqueKeys).bytes())
        return try LoomAssetValuePayload.decode(payload, limits: limits)
    }
}

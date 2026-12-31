import Foundation
@_spi(LoomTools) import LoomCore
import LoomCompiler

extension LoomAgentTools {
    func contractTest(_ input: [String: Any]) throws -> [String: Any] {
        guard let name = input["component"] as? String, let contract = previewContracts[name] else { throw LoomToolError("Unknown component") }
        let key = input["skin"] as? String ?? "builtin"
        let skin = try previewSkins?()[key]?()
        guard key == "builtin" || skin != nil else { throw LoomToolError("Unknown skin") }
        var request: [String: Any] = ["contract": try JSONSerialization.jsonObject(with: JSONEncoder().encode(contract)), "prelude": skin?.prelude ?? fullPrelude]
        if skin != nil { request["reference"] = fullPrelude }
        guard let report = try JSONSerialization.jsonObject(with: LoomToolRequest.run("contractTest", request)) as? [String: Any] else { throw LoomToolError("The contract report could not be read") }
        return report
    }
}

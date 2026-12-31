import Foundation
@_spi(LoomTools) import LoomCore
import LoomCompiler
@_spi(LoomTools) import LoomUI

enum LoomContractTests {
    struct Outcome: Decodable {
        var failures = [String]()
        var fired = Set<String>()
        var frames = [String: [Double]]()
        var events = Set<String>()
        var roles = Set<String>()
        var conditional = [String]()
    }

    private static func request(_ contract: LoomComponentContract, _ fields: [String: Any]) throws -> Data {
        var request = fields
        request["contract"] = try JSONSerialization.jsonObject(with: JSONEncoder().encode(contract))
        return try LoomToolRequest.run("contracts", request)
    }

    static func check(
        _ contract: LoomComponentContract,
        reference: ((String) throws -> Document)?,
        compile: (String) throws -> Document
    ) throws -> Outcome {
        var result = try exercise(contract, compile: compile)
        guard let reference, !result.failures.isEmpty else { return result }
        let builtin = try exercise(contract, compile: reference)
        struct Comparison: Decodable { let failures, conditional: [String] }
        let data = try request(contract, ["failures": result.failures, "reference": builtin.failures])
        let comparison = try JSONDecoder().decode(Comparison.self, from: data)
        result.failures = comparison.failures
        result.conditional = comparison.conditional
        return result
    }

    private static func exercise(_ contract: LoomComponentContract, compile: (String) throws -> Document) throws -> Outcome {
        let samples = try ([contract.sample] + contract.variants).map { sample in
            var variant = contract
            variant.sample = sample
            return try measure(variant, compile)
        }
        return try JSONDecoder().decode(Outcome.self, from: request(contract, ["samples": samples, "complete": true]))
    }

    private static func view(_ document: Document) -> LoomView {
        let view = LoomView(document: document, context: LoomUIContext(theme: .light, localize: { $0 }),
                            frame: CGRect(x: 0, y: 0, width: 400, height: 640), trust: .user, startsSources: false, rendersInitially: false)
        view.shapesOffMain = false
        view.runtime.developerTimerClock = { _, _, _ in nil }
        view.updateNow()
        return view
    }

    private static func measure(_ contract: LoomComponentContract, _ compile: (String) throws -> Document) throws -> [String: Any] {
        let (probe, slots) = try LoomComponentContracts.probe(contract)
        let call = contract.name + "(" + contract.sample + ")"
        let document = try compile(String(probe.dropLast(call.count)) + "VStack(spacing: 0) {\n" + call + "\nSpacer()\n}")
        var structural = contract
        structural.ids = []
        structural.roles = []
        var result = [String: Any]()
        result["issue"] = structural.violation(in: document, sampleState: slots)
        let host = view(document)
        let elements = host.elements(where: { _ in true }, limit: .max)
        let events = LoomScreenContract(document).events.keys
        result["events"] = Array(events)
        result["elements"] = elements.map { element -> [Any] in
            let f = element.frame
            let frame = [f.minX, f.minY, f.width, f.height].map(Double.init)
            return [element.style.id, element.style.accessibilityRole, element.kind == .button, frame.allSatisfy(\.isFinite) ? frame : []]
        }
        var actions = [(Element, Int32, PropKey)]()
        var visited = Set<Int32>()
        for element in elements where !events.isEmpty && document.nodes.indices.contains(Int(element.node)) {
            for prop in document.nodes[Int(element.node)].props {
                guard case let .action(index) = prop.value, visited.insert(index).inserted else { continue }
                actions.append((element, index, prop.key))
            }
        }
        var emitted = [[Any]]()
        if !actions.isEmpty || !contract.sizes.isEmpty {
            let data = try request(contract, ["actions": actions.map { $0.2.rawValue }])
            let plan = try LoomRecordFields(LoomJSON.decodeUTF8(data, maxBytes: 64 << 20, maxNodes: 2_000_000))
            if let source = try plan.optionalText("source") {
                let sizes = try view(compile(source))
                result["sizes"] = Dictionary(sizes.elements(where: { _ in true }, limit: .max).map { ($0.style.id, $0.style.text) }, uniquingKeysWith: { first, _ in first })
            }
            let inputs = try plan.list("inputs") { try LoomRecordFields.list($0) { try LoomRecordFields.list($0) { $0 } } }
            guard inputs.count == actions.count else { throw LoomRecordFields.Mismatch() }
            host.onEmit = { name, args in emitted.append([name, args.count]) }
            for ((element, index, _), calls) in zip(actions, inputs) {
                for input in calls { host.runtime.perform(action: index, on: element, arguments: input, directInput: true) }
            }
            host.onEmit = nil
        }
        result["emitted"] = emitted
        result["error"] = host.runtime.lastActionError
        return result
    }
}

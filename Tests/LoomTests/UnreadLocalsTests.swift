import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class UnreadLocalsTests: XCTestCase {
    private struct Random: RandomNumberGenerator {
        var state: UInt64
        mutating func next() -> UInt64 {
            state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
            return state ^ (state >> 29)
        }
    }

    private static let source = """
    state items = []
    state y = 0
    state show = true
    state log = ""
    VStack {
        let t = y * 2
        let label = "t" + y % 3
        for item, i in items key item.id {
            VStack {
                Text(item.name)
                HStack {
                    let title = item.name + "/" + item.kind
                    Text(title)
                    Button("Deep") { log = title + item.note + item.count + label + i }
                    if item.on {
                        let extra = item.info
                        Text(extra.city)
                        Button("Info") { log = extra.zip + extra.city + t }
                    }
                }
                if show { Text("\\(item.count)") } else { Text(label) }
                for tag, j in item.tags {
                    HStack {
                        Text(tag + j)
                        let deep = tag + item.kind
                        Button("Tag") { log = deep + item.note + item.info.zip + t + j }
                        Text(join(map(item.tags, u => u + item.kind), ","))
                    }
                }
                Group { Text(item.info.city) }
                Button("Whole") { log = jsonEncode(item) ?? "" }
            }
        }
    }
    """

    private func record(_ id: Int, _ random: inout Random) -> Value {
        func pick(_ values: [String]) -> Value { .string(values.randomElement(using: &random) ?? "") }
        return .record([
            "id": .int(id), "name": pick(["a", "b", "c"]), "kind": pick(["k", "l"]), "note": pick(["n", "m", "o"]),
            "count": .int(Int.random(in: 0..<3, using: &random)), "on": .bool(Bool.random(using: &random)),
            "info": .record(["city": pick(["p", "q"]), "zip": pick(["1", "2", "3"])]),
            "tags": .list((0..<Int.random(in: 0..<3, using: &random)).map { _ in pick(["x", "y", "z"]) }),
        ])
    }

    private func texts(_ element: Element) -> [String] {
        (element.kind == .text ? [element.style.text] : []) + element.children.flatMap(texts)
    }

    private func buttons(_ element: Element) -> [Element] {
        (element.style.onTap != nil ? [element] : []) + element.children.flatMap(buttons)
    }

    private func logs(_ runtime: LoomRuntime) throws -> [Value?] {
        try buttons(runtime.root).map { button in
            runtime.perform(action: try XCTUnwrap(button.style.onTap), on: button)
            return runtime.value(of: "log")
        }
    }

    func testFieldPatchesReachEveryTextAndActionThatReadsThem() throws {
        let document = try LoomCompiler.compile(Self.source)
        for trust in [LoomTrust.app, .untrusted] {
            var random = Random(state: 0x10ca1)
            var items = (0..<5).map { record($0, &random) }
            var y = 0, show = true
            let runtime = LoomRuntime(document: document, initialState: ["items": .list(items)], trust: trust)
            for step in 0..<400 {
                for _ in 0..<Int.random(in: 1...3, using: &random) {
                    let index = Int.random(in: 0..<items.count, using: &random)
                    guard case let .record(old) = items[index], let id = old["id"], case let .record(new) = record(id.asInt ?? 0, &random) else { return XCTFail() }
                    switch Int.random(in: 0..<6, using: &random) {
                    case 0:
                        y += 1
                        runtime.set("y", .int(y))
                    case 1:
                        show.toggle()
                        runtime.set("show", .bool(show))
                    case 2:
                        items[index] = .record(new)
                        runtime.set("items", .list(items))
                    default:
                        let names = ["name", "kind", "note", "count", "on", "info", "tags"].shuffled(using: &random).prefix(Int.random(in: 1...2, using: &random))
                        var fields: [String: Value] = [:]
                        var merged = Dictionary(uniqueKeysWithValues: old.map { ($0.0, $0.1) })
                        for name in names {
                            fields[name] = new[name]
                            merged[name] = new[name]
                        }
                        let patched = Value.record(LoomRecord(merged))
                        XCTAssertEqual(runtime.applyListOps("items", [.patch(key: id, fields: fields, at: index)]), patched != items[index])
                        items[index] = patched
                    }
                }
                _ = runtime.flush()
                let fresh = LoomRuntime(document: document, initialState: ["items": .list(items), "y": .int(y), "show": .bool(show)], trust: trust)
                XCTAssertEqual(texts(runtime.root), texts(fresh.root), "\(trust) step \(step)")
                XCTAssertEqual(try logs(runtime), try logs(fresh), "\(trust) step \(step)")
                if texts(runtime.root) != texts(fresh.root) { break }
            }
        }
    }

    func testAPatchedFieldNobodyShowsLeavesTheRowAlone() throws {
        let document = try LoomCompiler.compile(Self.source)
        var random = Random(state: 7)
        let runtime = LoomRuntime(document: document, initialState: ["items": .list((0..<5).map { record($0, &random) })], trust: .app)
        _ = runtime.flush()
        let before = runtime.stats.evaluations
        XCTAssertTrue(runtime.applyListOps("items", [.patch(key: 2, fields: ["note": "new"], at: 2)]))
        _ = runtime.flush()
        XCTAssertEqual(runtime.stats.evaluations, before)
        XCTAssertTrue(try logs(runtime).contains { $0?.asString?.contains("new") == true })
    }
}

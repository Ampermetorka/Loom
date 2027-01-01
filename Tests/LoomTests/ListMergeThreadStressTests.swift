import Foundation
import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class ListMergeThreadStressTests: XCTestCase {
    private static let source = """
    import stress
    state rows = ["head": [], "rest": []] from stress.rows()
    state feed = [] from stress.feed()
    state query = ""
    state decision: any = null
    state picked = 0

    func label(row) = row.title + " " + str(row.count) + (row.muted ? " m" : "")

    on decide(kind, items) {
        decision = ["kind": kind, "count": len(items), "first": len(items) > 0 ? label(items[0]) : "", "sum": len(items) > 0 ? items[0].count : 0]
        picked = picked + 1
    }

    on filter(text) {
        query = text
    }

    VStack {
        List {
            for row in rows.head key row.id {
                Text(label(row))
            }
            for row in rows.rest key row.id {
                HStack {
                    Text(label(row))
                    if row.count > 3 { Text(str(row.count)) }
                    for chip in row.chips key chip.id { Text(chip.title) }
                }
            }
        }
        List {
            for item in feed key item.id {
                Text(item.title + query)
            }
        }
    }
    """

    private static let declaration = LoomLibrary(name: "stress", summary: "", functions: [
        LoomFunction("rows", kind: .source, summary: ""),
        LoomFunction("feed", kind: .source, summary: ""),
    ])

    private typealias Rng = SeededGenerator

    private static let rowShape = LoomShape.builder(["chips", "count", "id", "muted", "next", "title"])
    private static let chipShape = LoomShape.builder(["id", "title"])

    private final class RowsPreparer {
        var records: [String: Value] = [:]
        var order: [String] = []
        var rng: Rng
        var counter = 0

        init(seed: UInt64) {
            rng = Rng(state: seed)
            for _ in 0..<160 { order.append(makeKey()) }
        }

        func makeKey() -> String {
            counter += 1
            return "c\(counter)"
        }

        func record(_ key: String) -> Value {
            if let cached = records[key], rng.next(100) < 70 { return cached }
            let chips = (0..<rng.next(3)).map { i in ListMergeThreadStressTests.chipShape.make(.string("\(key).\(i)"), .string("tag \(rng.next(9))")) }
            let value = ListMergeThreadStressTests.rowShape.make(.list(chips), .int(rng.next(12)), .string(key), .bool(rng.next(100) < 20), .string(""), .string("Chat \(key) \(rng.next(1000))"))
            records[key] = value
            return value
        }

        func link(_ list: inout [Value]) {
            var next = ""
            for i in list.indices.reversed() {
                guard case var .record(fields) = list[i], case let .string(id)? = fields["id"] else { continue }
                defer { next = id }
                if case let .string(current)? = fields["next"], current == next { continue }
                list[i] = .null
                if let index = records.index(forKey: id) { records.values[index] = .null }
                fields["next"] = .string(next)
                let value = Value.record(fields)
                if records[id] != nil { records[id] = value }
                list[i] = value
            }
        }

        func step() -> Value {
            switch rng.next(6) {
            case 0:
                order.insert(makeKey(), at: rng.next(order.count + 1))
            case 1 where order.count > 20:
                let key = order.remove(at: rng.next(order.count))
                records.removeValue(forKey: key)
            case 2 where order.count > 2:
                let key = order.remove(at: rng.next(order.count))
                order.insert(key, at: 0)
            default:
                let key = order[rng.next(order.count)]
                records.removeValue(forKey: key)
            }
            if rng.next(100) < 5 { records.removeAll() }
            let headCount = min(3, order.count)
            var head = order.prefix(headCount).map(record)
            var rest = order.dropFirst(headCount).map(record)
            link(&rest)
            link(&head)
            return .record(["head": .list(head), "rest": .list(rest)])
        }
    }

    private final class Hub {
        private let lock = NSLock()
        private var latest: Value?
        private var subscribers: [(Value) -> Void] = []

        func attach(_ emit: @escaping (Value) -> Void) -> () -> Void {
            lock.lock()
            subscribers.append(emit)
            let replay = latest
            lock.unlock()
            if let replay { emit(replay) }
            return { [weak self] in self?.lock.withLock { self?.subscribers.removeAll() } }
        }

        func deliver(_ value: Value) {
            lock.lock()
            let previous = latest
            latest = value
            if case let .list(old)? = previous, case let .list(new) = value {
                _ = LoomListMerge.mergeKeyed(left: old, right: new, id: Hub.key, isEqual: LazyEdit.same)
                for (i, pair) in zip(old, new).enumerated() where !LazyEdit.same(pair.0, pair.1) {
                    _ = LoomListMerge.diffUpdateOp(key: Hub.key(pair.1), old: pair.0, new: pair.1, at: i)
                }
            }
            let targets = subscribers
            lock.unlock()
            for emit in targets { emit(value) }
        }

        static func key(_ value: Value) -> Value {
            if case let .record(r) = value { return r["id"] ?? .null }
            return .null
        }
    }

    private final class Counters {
        private let lock = NSLock()
        private var values: [String: Int] = [:]
        func add(_ name: String) {
            lock.withLock { values[name, default: 0] += 1 }
        }
        var summary: String {
            lock.lock()
            defer { lock.unlock() }
            return values.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }.joined(separator: " ")
        }
    }

    private func runStress(seconds: Double, seed: UInt64) throws {
        let saved = LoomListOps.enabled
        defer { LoomListOps.enabled = saved }
        LoomListOps.enabled = true

        let document = try LoomCompiler.compile(Self.source, libraries: LoomLibraries([Self.declaration]), trust: .app)
        let hub = Hub()
        let counters = Counters()
        let rowsLock = NSLock()
        var rowsEmit: ((Value) -> Void)?
        let libraries = LoomLibraries([Self.declaration])
        libraries.implementSource("stress.rows") { _, _, update in
            rowsLock.withLock { rowsEmit = update }
            return {}
        }
        libraries.implementSource("stress.feed") { _, _, update in
            hub.attach(update)
        }
        let runtime = try XCTUnwrap(LoomHeadlessPage.open(document: document, libraries: libraries, trust: .app))
        let rowsSlot = try XCTUnwrap(document.slot(named: "rows"))
        runtime.activateSources()
        _ = runtime.flush()

        let stop = NSLock()
        var stopped = false
        let handoff = NSLock()
        var prepared: Value?
        let prepareQueue = DispatchQueue(label: "stress.prepare", qos: .utility)
        let feedQueue = DispatchQueue(label: "stress.feed", qos: .userInitiated)
        let group = DispatchGroup()

        prepareQueue.async(group: group) {
            let preparer = RowsPreparer(seed: seed)
            while !stop.withLock({ stopped }) {
                let next = preparer.step()
                counters.add("prepared")
                handoff.withLock { prepared = next }
                let emit = rowsLock.withLock { rowsEmit }
                emit?(next)
            }
        }

        feedQueue.async(group: group) {
            var rng = Rng(state: seed ^ 0xFEED)
            var items: [Value] = (0..<120).map { i in .record(["id": .int(i), "title": .string("Post \(i)")]) }
            var nextId = 120
            while !stop.withLock({ stopped }) {
                switch rng.next(4) {
                case 0:
                    items.insert(.record(["id": .int(nextId), "title": .string("Post \(nextId)")]), at: rng.next(items.count + 1))
                    nextId += 1
                case 1 where items.count > 10:
                    items.remove(at: rng.next(items.count))
                default:
                    let i = rng.next(items.count)
                    items[i] = .record(["id": Hub.key(items[i]), "title": .string("Edited \(rng.next(1000))")])
                }
                hub.deliver(.list(items))
                counters.add("hub")
            }
        }

        for index in 0..<3 {
            group.enter()
            Thread.detachNewThread {
                let shell = LoomTestPage(document: document, libraries: libraries, trust: .app)
                var rng = Rng(state: seed &+ UInt64(index) &* 977)
                while !stop.withLock({ stopped }) {
                    let items: [Value] = (0..<(1 + rng.next(6))).map { i in
                        Self.rowShape.make(.list([]), .int(rng.next(9)), .string("s\(i)"), .bool(rng.next(100) < 30), .string(""), .string("Row \(rng.next(50))"))
                    }
                    _ = shell.handle("decide", [.string("k\(rng.next(4))"), .list(items)])
                    _ = shell.value(of: "decision")
                    shell.flush()
                    counters.add("shell")
                }
                group.leave()
            }
        }

        var rng = Rng(state: seed ^ 0xA11)
        let deadline = Date().addingTimeInterval(seconds)
        while Date() < deadline {
            let snapshot = handoff.withLock {
                defer { prepared = nil }
                return prepared
            }
            if let snapshot {
                if rng.next(100) < 50 {
                    runtime.set("rows", snapshot)
                    counters.add("snapshot")
                } else if case let .record(next) = snapshot, case let .record(current)? = runtime.value(of: "rows"),
                          case let .list(old)? = current["rest"], case let .list(new)? = next["rest"] {
                    let merged = LoomListMerge.mergeKeyed(left: old, right: new, id: Hub.key, isEqual: LazyEdit.same)
                    let ops = merged.removed.reversed().map { LoomListOp.remove(key: Hub.key(old[$0]), at: $0) }
                        + merged.inserted.map { .insert(at: $0.newIndex, record: $0.item) }
                        + merged.updated.map { .update(key: Hub.key($0.item), record: $0.item, at: $0.newIndex) }
                    if runtime.applyListOps(slot: rowsSlot, field: "rest", ops) {
                        counters.add("mainOps")
                    } else {
                        runtime.set("rows", snapshot)
                        counters.add("mainSet")
                    }
                }
            }
            if rng.next(100) < 10 { _ = runtime.handle("filter", [.string(rng.next(100) < 50 ? "" : "x")]) }
            _ = runtime.flush()
            counters.add("flush")
            RunLoop.main.run(until: Date().addingTimeInterval(0.0005))
        }
        stop.withLock { stopped = true }
        while group.wait(timeout: .now() + 0.01) == .timedOut {
            RunLoop.main.run(until: Date().addingTimeInterval(0.001))
        }
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        _ = runtime.flush()
        runtime.stopSources()
        print("stress \(counters.summary) feed=\(runtime.value(of: "feed")?.asList?.count ?? -1)")

        guard case let .record(rows)? = runtime.value(of: "rows"), case let .list(rest)? = rows["rest"] else {
            return XCTFail("rows lost their shape")
        }
        for row in rest {
            guard case let .record(fields) = row, case .string? = fields["id"] else { return XCTFail("a row lost its record shape") }
        }
    }

    func testListMergeFromTwoThreadsAsTheHostsDo() throws {
        let seconds = Double(ProcessInfo.processInfo.environment["LOOM_STRESS_SECONDS"] ?? "") ?? 0.5
        let rounds = Int(ProcessInfo.processInfo.environment["LOOM_STRESS_ROUNDS"] ?? "") ?? 1
        for round in 0..<rounds {
            try runStress(seconds: seconds, seed: 0x5EED + UInt64(round))
            try runStress(seconds: seconds, seed: 0xD1FF + UInt64(round))
        }
    }
}

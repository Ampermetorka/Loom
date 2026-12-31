import AppKit
import XCTest
@testable import LoomCore
import LoomCompiler
@testable import LoomUI

final class ReorderActivityTests: LoomUITestCase {
    private var point = CGPoint.zero
    private var events: [String] = []

    private func press(_ view: LoomView) {
        point = CGPoint(x: 20, y: 20)
        send(.leftMouseDown, to: view, point, at: 0)
    }

    private func drag(_ view: LoomView, to y: CGFloat) {
        point.y = y
        send(.leftMouseDragged, to: view, point, at: 0)
        XCTAssertNotNil(rowHole(view))
    }

    private func settle(_ view: LoomView) {
        view.rustPage?.clock = { Date().timeIntervalSince1970 + 1 }
        view.rustPage?.sync(.motion)
        view.rustPage?.flushPendingSync()
        view.rustPage?.clock = nil
    }

    private static let source = """
        state rows = ["a", "b", "c"]
        VStack(spacing: 0) {
            for row in rows key row {
                Rect().frame(height: 40).fillWidth().background(.accent).id(row).onTap { emit("tap", row) }
            }.onMove { emit("move", from, to) }
        }
        """
    private func view(_ source: String = ReorderActivityTests.source, height: CGFloat = 120) throws -> LoomView {
        let view = shown(try loomView(source, width: 200, height: height, trust: .app, encoded: true))
        events = []
        view.onEmit = { [weak self] name, args in self?.events.append(name + ":" + args.map(\.text).joined(separator: ",")) }
        return view
    }

    func testIdlePendingCancelAndUnclaimedRelease() throws {
        let view = try view()
        XCTAssertFalse(view.isReordering)
        press(view)
        XCTAssertTrue(view.isReordering)
        send(.leftMouseUp, to: view, point, at: 0)
        XCTAssertEqual(events, ["tap:a"])
        XCTAssertFalse(view.isReordering)
        press(view)
        XCTAssertTrue(view.isReordering)
        view.cancelPressForReorder()
        XCTAssertFalse(view.isReordering)
    }

    func testARowDragsWhenPointerLockOrAPluginDeclinesItsPress() throws {
        final class Plugin: LoomViewPlugin {
            let claims: Bool
            init(claims: Bool) { self.claims = claims }
            func didRender(_ view: LoomView) {}
            func detach(_ view: LoomView) {}
            func mouseDown(_ view: LoomView, at point: CGPoint, event: LoomInputEvent) -> Bool { claims }
        }
        for claim in [nil, false, true] as [Bool?] {
            let source = Self.source.replacingOccurrences(of: ".id(row)", with: #".id(row).onPress { if pressed { emit("began") } else { emit("ended") } }"#)
            let view = try view(claim == nil ? source.replacingOccurrences(of: "\n}", with: "\n    Rect().frame(height: 40).onLook { emit(\"look\") }\n}") : source, height: 160)
            if let claim { view.plugins.append(Plugin(claims: claim)) }
            view.window?.orderFrontRegardless()
            NSApplication.shared.sendEvent(event(view, .leftMouseDown, CGPoint(x: 20, y: 20)))
            XCTAssertEqual(view.rustPress, claim != true)
            XCTAssertEqual(events, claim == true ? [] : ["began:"])
            NSApplication.shared.sendEvent(event(view, .leftMouseDragged, CGPoint(x: 20, y: 85)))
            XCTAssertEqual(rowHole(view), claim == true ? nil : 2)
            NSApplication.shared.sendEvent(event(view, .leftMouseUp, CGPoint(x: 20, y: 85)))
            settle(view)
            XCTAssertEqual(events, claim == true ? [] : ["began:", "ended:", "move:0,2"])
        }
    }

    func testActiveAndLandingRemainOwnedUntilCompletion() throws {
        let view = try view()
        press(view)
        drag(view, to: 70)
        XCTAssertTrue(view.isReordering)
        drag(view, to: 85)
        send(.leftMouseUp, to: view, point, at: 0)
        XCTAssertTrue(view.isReordering)
        XCTAssertFalse(view.rustPress)
        settle(view)
        XCTAssertFalse(view.isReordering)
        XCTAssertEqual(events, ["move:0,2"])
    }

    func testContextRefreshRevertsAHeldDragAndCommitsAReleasedDrop() throws {
        let view = try view()
        var found: Element?
        view.runtime.root.forEachDescendant { if found == nil, $0.kind == .forEach { found = $0 } }
        let list = try XCTUnwrap(found)
        let context = LoomUIContext(theme: .dark, localize: { $0 })
        dragFirstRowDown(view, to: 85)
        view.update(context: context)
        XCTAssertFalse(view.isReordering)
        XCTAssertEqual(list.children.map { $0.key.text }, ["a", "b", "c"])
        XCTAssertEqual(events, [])
        view.updateNow()
        let time = Date().timeIntervalSince1970
        view.rustPage?.clock = { time }
        defer { view.rustPage?.clock = nil }
        dragFirstRowDown(view, to: 85)
        send(.leftMouseUp, to: view, point, at: 0)
        XCTAssertTrue(view.isReordering)
        XCTAssertEqual(events, [])
        view.update(context: context)
        XCTAssertFalse(view.isReordering)
        XCTAssertEqual(events, ["move:0,2"])
    }

    func testBecomingBusyCancelsAStartedDrag() throws {
        let view = try view("state pending = false\n" + Self.source + ".busy(pending)")
        for dragging in [false, true] {
            view.runtime.set("pending", .bool(false))
            view.updateNow()
            press(view)
            if dragging { drag(view, to: 70) }
            view.runtime.set("pending", .bool(true))
            view.updateNow()
            XCTAssertFalse(view.isReordering)
            send(.leftMouseUp, to: view, point, at: 0)
        }
        XCTAssertEqual(events, [])
    }

    func testARowThatShowsNothingDoesNotStopADrag() throws {
        let source = """
        state rows = ["a", "x", "b", "c"]
        VStack(spacing: 0) {
            for row in rows key row {
                if row != "x" { Rect().frame(height: 40).fillWidth().background(.accent).id(row) }
            }.onMove { emit("move", from, to) }
        }
        """
        let view = try view(source)
        dragFirstRowDown(view)
        send(.leftMouseUp, to: view, point, at: 0)
        view.update(context: LoomUIContext(theme: .dark, localize: { $0 }))
        XCTAssertEqual(events, ["move:0,3"])
    }

    func testRemovingActiveRowClearsActivity() throws {
        let view = try view()
        press(view)
        drag(view, to: 70)
        XCTAssertTrue(view.isReordering)
        view.runtime.set("rows", .list([.string("z")]))
        view.updateNow()
        XCTAssertFalse(view.isReordering)
    }

    func testInsertingARowAboveADraggedRowCancelsTheDrag() throws {
        let view = try view()
        press(view)
        drag(view, to: 70)
        drag(view, to: 65)
        view.runtime.set("rows", .list([.string("x"), .string("a"), .string("b"), .string("c")]))
        view.updateNow()
        XCTAssertFalse(view.isReordering)
        send(.leftMouseUp, to: view, point, at: 0)
        XCTAssertEqual(events, [])
    }

    private func countedRows(_ ids: [String], count: Int) -> Value {
        .list(ids.map { .record(["id": .string($0), "count": .int(count)]) })
    }

    private func countedView(lazy: Bool) throws -> LoomView {
        let rows = """
        for row in rows key row.id {
            Text("\\(row.id)\\(row.count)").frame(height: 40).fillWidth().background(.accent).id(row.id)
        }.onMove { emit("move", from, to) }
        """
        let source = """
        state rows = map(["a", "b", "c", "d"], id => ["id": id, "count": 0])
        on count(value) { rows[3].count = value }
        \(lazy ? "ScrollView { List(spacing: 0) { \(rows) } }" : "VStack(spacing: 0) { \(rows) }")
        """
        return try view(source, height: 160)
    }

    private func rowIDs(_ view: LoomView) -> [String] {
        ["a", "b", "c", "d"].compactMap { id in view.element(id: id).map { (id, view.rect(of: $0).minY) } }.sorted { $0.1 < $1.1 }.map(\.0)
    }

    private func dragFirstRowDown(_ view: LoomView, to y: CGFloat = 100) {
        press(view)
        drag(view, to: 70)
        drag(view, to: y)
    }

    func testChangingARowsValueKeepsTheDrag() throws {
        for lazy in [false, true] {
            for wholeList in [false, true] {
                let view = try countedView(lazy: lazy)
                let update = { (count: Int) in
                    if wholeList {
                        view.runtime.set("rows", self.countedRows(["a", "b", "c", "d"], count: count))
                    } else {
                        _ = view.runtime.handle("count", [.int(count)])
                    }
                    view.updateNow()
                }
                dragFirstRowDown(view)
                XCTAssertEqual(rowIDs(view), ["b", "c", "a", "d"])
                update(1)
                XCTAssertTrue(view.isReordering, "lazy \(lazy), whole list \(wholeList)")
                XCTAssertEqual(rowIDs(view), ["b", "c", "a", "d"])
                drag(view, to: 145)
                send(.leftMouseUp, to: view, point, at: 0)
                update(2)
                XCTAssertEqual(rowIDs(view), ["b", "c", "d", "a"])
                settle(view)
                XCTAssertEqual(events, ["move:0,3"])
                update(3)
                XCTAssertEqual(rowIDs(view), ["a", "b", "c", "d"])
            }
        }
    }

    func testChangingTheRowOrderStillCancelsTheDrag() throws {
        for lazy in [false, true] {
            for ids in [["a", "b", "d", "c"], ["a", "b", "c"]] {
                let view = try countedView(lazy: lazy)
                dragFirstRowDown(view)
                view.runtime.set("rows", countedRows(ids, count: 0))
                view.updateNow()
                XCTAssertFalse(view.isReordering)
                XCTAssertEqual(rowIDs(view), ids)
                send(.leftMouseUp, to: view, point, at: 0)
                XCTAssertEqual(events, [])
            }
        }
    }

    func testNativeLandingCompletionClearsActivity() throws {
        let view = try view()
        dragFirstRowDown(view, to: 85)
        send(.leftMouseUp, to: view, point, at: 0)
        XCTAssertTrue(view.isReordering)
        let ended = expectation(description: "native landing completed")
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) {
            CATransaction.flush()
            ended.fulfill()
        }
        wait(for: [ended], timeout: 3)
        XCTAssertFalse(view.isReordering)
        XCTAssertEqual(events, ["move:0,2"])
    }
}

func rowHole(_ view: LoomView) -> Int? {
    view.rustPage?.flushPendingSync()
    var row = view.rustPage?.observe([.string("rowHole")])
    return row?.count()
}

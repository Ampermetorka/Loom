@testable import LoomDesktop
@_spi(LoomDesktop) @testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class ReorderTests: ScreenTestCase {
    override var holdsClock: Bool { true }

    private static let list = """
    state rows = ["a", "b", "c", "d"]
    state fixed = ""
    state busy = false
    VStack(spacing: 0) {
        for row in rows key row {
            Rect().frame(width: 200, height: 40).id(row).moveDisabled(row == fixed).onTap { emit("tap", row) }
        }.onMove { emit("move", from, to) }
        Spacer()
    }.busy(busy)
    """

    private func press(_ screen: Screen, _ x: Double, _ y: Double) { screen.down(CGPoint(x: x, y: y), button: 0, clicks: 1, modifiers: 0) }
    private func drag(_ screen: Screen, _ x: Double, _ y: Double) { screen.move(CGPoint(x: x, y: y), held: true) }
    private func release(_ screen: Screen, _ x: Double, _ y: Double) { screen.up(CGPoint(x: x, y: y), button: 0, clicks: 1, modifiers: 0) }

    private func settle(_ screen: Screen) {
        time += 1
        screen.frame(size, scale: 1, time: time)
    }

    private func drop(_ screen: Screen, _ x: Double, _ y: Double) {
        release(screen, x, y)
        settle(screen)
    }

    private func ids(_ screen: Screen, _ points: [CGPoint]) -> String {
        points.map { screen.hit($0) { !$0.style.id.isEmpty }?.element.style.id ?? "-" }.joined()
    }

    private func editingList(hold: Bool = false) throws -> Screen {
        let screen = try open("""
        state draft = ""
        VStack(spacing: 0) {
            TextField("Name", text: $draft).frame(width: 200, height: 40).id("name")
            for n in [0, 1, 2, 3] key n {
                Rect().frame(width: 200, height: 40).disabled(n == 3).onTap { emit("tap") }.onMenu { emit("menu") }
            }.onMove(hold: \(hold)) { emit("move", from, to, draft) }
            Spacer()
        }
        """)
        screen.click(CGPoint(x: 20, y: 20))
        screen.edit(0, session: try XCTUnwrap(screen.editorSession), range: nil, text: "Ada", selected: nil)
        return screen
    }

    func testAPressWithoutALiftKeepsTheFieldAndSelection() throws {
        for (hold, y, dy) in [(false, 60, 0), (true, 60, 0), (false, 60, 1), (false, 180, 0)] {
            let screen = try editingList(hold: hold)
            let session = try XCTUnwrap(screen.editorSession)
            screen.edit(3, session: session, range: 1..<3, text: "", selected: nil)
            press(screen, 100, Double(y))
            XCTAssertEqual(screen.rustHoldsRow, y != 180)
            if hold { screen.frame(size, scale: 1, time: 0.1) }
            if dy != 0 { drag(screen, 100, Double(y + dy)) }
            XCTAssertFalse(screen.isLiftingRow)
            XCTAssertEqual(screen.editorSession, session)
            release(screen, 100, Double(y + dy))
            XCTAssertEqual(screen.editorSession, session)
            XCTAssertEqual(screen.fieldSelection, 1..<3)
            XCTAssertEqual(screen.activeEditor?.text ?? screen.painter.field?.edit.text, "Ada")
        }
    }

    func testDraggingAnotherRowEndsEditingAndKeepsTheText() throws {
        for hold in [false, true] {
            let screen = try editingList(hold: hold)
            let session = try XCTUnwrap(screen.editorSession)
            screen.edit(1, session: session, range: nil, text: "に", selected: 1..<1)
            press(screen, 100, 60)
            XCTAssertTrue(screen.rustHoldsRow)
            XCTAssertEqual(screen.editorSession, session)
            XCTAssertTrue(screen.isComposingText)
            if hold { settle(screen) } else { drag(screen, 100, 140) }
            XCTAssertTrue(screen.isLiftingRow)
            XCTAssertNil(screen.editorSession)
            if hold { drag(screen, 100, 140) }
            drop(screen, 100, 140)
            XCTAssertEqual(events, ["move 0 2 Adaに"])
            XCTAssertFalse(screen.rustHoldsRow)
            XCTAssertFalse(screen.showsMenu)
        }
    }

    func testAFieldInsideAMovableRowOwnsClicksAndSelectionDrags() throws {
        prepareDesktopText()
        let screen = try open("""
        state draft = "Ada Lovelace"
        VStack(spacing: 0) {
            for n in [0, 1] key n {
                HStack { TextField("Name", text: $draft).frame(width: 180, height: 40) }
            }.onMove { emit("move") }
            Spacer()
        }
        """)
        let p = CGPoint(x: 24, y: 20)
        screen.click(p)
        XCTAssertFalse(screen.rustHoldsRow)
        let session = try XCTUnwrap(screen.editorSession)
        press(screen, p.x, p.y)
        drag(screen, 130, 65)
        XCTAssertFalse(screen.rustHoldsRow)
        release(screen, 130, 65)
        XCTAssertFalse(try XCTUnwrap(screen.fieldSelection).isEmpty)
        screen.down(p, button: 0, clicks: 2, modifiers: 0)
        XCTAssertFalse(screen.rustHoldsRow)
        screen.up(p, button: 0, clicks: 2, modifiers: 0)
        XCTAssertEqual(screen.fieldSelection, 0..<3)
        XCTAssertEqual(screen.editorSession, session)
        XCTAssertEqual(events, [])
    }

    func testAnEmbeddedFieldKeepsEditingUntilTheRowLifts() throws {
        let child = try make(Self.list
            .replacingOccurrences(of: "for row", with: #"TextField("Name", text: $fixed).frame(width: 200, height: 40)"# + "\nfor row")
            .replacingOccurrences(of: ".onMove {", with: ".onMove(hold: true) {")
            .replacingOccurrences(of: "from, to)", with: "from, to, fixed)"), ["fixed": .string("Ada")])
        let screen = try make(#"Media("screen:child").frame(width: 200, height: 200)"#)
        screen.embedded = { _ in child }
        screen.frame(size, scale: 1, time: 0)
        let field = CGPoint(x: 100, y: 20)
        screen.click(field)
        let session = try XCTUnwrap(child.editorSession)
        screen.edit(3, session: session, range: 1..<3, text: "", selected: nil)
        screen.click(CGPoint(x: 100, y: 60))
        XCTAssertEqual(child.editorSession, session)
        XCTAssertEqual(child.fieldSelection, 1..<3)
        screen.click(field)
        screen.edit(1, session: try XCTUnwrap(child.editorSession), range: 3..<3, text: "に", selected: 1..<1)
        XCTAssertTrue(child.isComposingText)
        press(screen, 100, 60)
        XCTAssertTrue(child.isComposingText)
        settle(screen)
        XCTAssertNil(child.editorSession)
        drag(screen, 100, 140)
        drop(screen, 100, 140)
        XCTAssertEqual(events, ["tap a", "move 0 2 Adaに"])
    }

    func testChipsKeepTheirWidthsWhenAnActionMovesThem() throws {
        let screen = try open("""
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) {
                for chip in [["id": "a", "width": 30], ["id": "b", "width": 60], ["id": "c", "width": 90]] key chip.id {
                    Rect().frame(width: chip.width, height: 40).id(chip.id)
                }.onMove { emit("move", from, to) }
            }
            Spacer()
        }.frame(width: 200)
        """)
        let points = [10, 55, 65, 85, 95, 175].map { CGPoint(x: $0, y: 20) }
        XCTAssertEqual(ids(screen, points), "abbbcc")
        let chip = try XCTUnwrap(screen.hit(points[0]) { $0.style.id == "a" }?.element)
        screen.moveRow(of: chip, by: 1)
        settle(screen)
        XCTAssertEqual(events, ["move 0 1"])
        XCTAssertEqual(ids(screen, points), "bbaacc")
        XCTAssertNil(screen.move(chip, to: 2))
        settle(screen)
        XCTAssertEqual(ids(screen, points), "bbccca")
    }

    private func openLongList(_ list: String, count: Int, fixed: Int = -1) throws -> Screen {
        try open("""
        VStack(spacing: 0) {
            ScrollView { \(list)(spacing: 0) { for row in range(\(count)) key row { Rect().frame(width: 200, height: 40).id("\\(row)").moveDisabled(row == \(fixed)) }.onMove { emit("move", from, to) } } }.frame(width: 200, height: 160)
            Rect().frame(width: 200, height: 40)
        }
        """)
    }

    func testMovingPastTheRealizedRowsChecksWhetherTheNeighborIsMovable() throws {
        func boundary(in screen: Screen) throws -> (Element, Element, Int) {
            screen.wakeForReading()
            let loop = try XCTUnwrap(screen.runtime.lazyForEaches.first)
            let row = try XCTUnwrap(loop.children.last)
            let from = try XCTUnwrap(loop.reorderIndex(of: row))
            XCTAssertLessThan(from + 1, loop.rowCount)
            XCTAssertNil(loop.lazyRows?[from + 1])
            XCTAssertTrue(loop.movableRange(around: from)?.contains(from + 1) == true)
            return (loop, row, from)
        }

        let screen = try openLongList("List", count: 100)
        let (_, row, from) = try boundary(in: screen)
        screen.moveRow(of: row, by: 1)
        XCTAssertEqual(events, ["move \(from) \(from + 1)"])

        events.removeAll()
        let fixed = try openLongList("List", count: 100, fixed: from + 1)
        let (loop, last, index) = try boundary(in: fixed)
        XCTAssertEqual(index, from)
        fixed.moveRow(of: last, by: 1)
        XCTAssertEqual(loop.lazyRows?[from + 1]?.isMovableRow, false)
        XCTAssertTrue(events.isEmpty)
    }

    func testADragInsideAHeldChipKeepsTheDragWhenTheHoldIsDue() throws {
        let screen = try open("""
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) { for chip in ["a", "b"] key chip { Rect().frame(width: 50, height: 40).id(chip).onDrag { emit("drag", ended) } }.onMove(hold: true) { emit("move", from, to) } }
            Spacer()
        }
        """)
        press(screen, 25, 20)
        drag(screen, 35, 20)
        XCTAssertFalse(screen.rustHoldsRow)
        settle(screen)
        XCTAssertFalse(screen.rustHoldsRow)
        release(screen, 35, 20)
        XCTAssertEqual(take(), ["drag false", "drag true"])

        hold(Desktop.screen, screen) { Desktop.screen = $0 }
        mouse(1, 25, 20, 0, 1, 0)
        screen.clock.uptime = { 0.4 }
        mouse(0, 40, 20, 1, 0, 0)
        mouse(0, 75, 20, 1, 0, 0)
        mouse(2, 75, 20, 0, 1, 0)
        settle(screen)
        XCTAssertEqual(events, ["move 0 1"])
    }

    func testEscapeAfterTheHoldOfARowStaysInThePage() throws {
        hold(Desktop.leave, { XCTFail("Escape reached the window") }) { Desktop.leave = $0 }
        for way in ["wheel", "exit", "escape alone"] {
            let screen = try open(Self.list.replacingOccurrences(of: ".onMove {", with: ".onMove(hold: true) {"))
            hold(Desktop.screen, screen) { Desktop.screen = $0 }
            mouse(1, 100, 20, 0, 1, 0)
            screen.clock.uptime = { 0.4 }
            if way == "wheel" { scroll(100, 20, 0, -1, false) } else if way == "exit" { mouse(3, 0, 0, 0, 0, 0) }
            XCTAssertEqual(screen.isLiftingRow, way != "escape alone", way)
            key(0, UInt32(try XCTUnwrap(Screen.keys.firstIndex(of: "escape"))), 0)
            XCTAssertFalse(screen.rustHoldsRow)
            mouse(2, 100, 20, 0, 1, 0)
        }
    }

    func testAFadingRowLeavesADragInsideAnotherRowAlone() throws {
        let screen = try open("""
        state level = 0.5
        VStack(spacing: 0) {
            for row in ["a", "b", "c", "d"] key row {
                HStack(spacing: 0) {
                    Slider(value: $level).frame(width: 100, height: 40)
                    Rect().frame(width: 100, height: 40).onDrag { emit("drag", ended) }
                }.id(row)
            }.onMove { emit("move", from, to) }
        }
        """)
        hold(Desktop.screen, screen) { Desktop.screen = $0 }
        let row = try XCTUnwrap(screen.hit(CGPoint(x: 150, y: 100)) { $0.style.id == "c" }?.element)
        let ghost = try XCTUnwrap(screen.ghost(of: row))
        mouse(1, 150, 20, 0, 1, 0)
        screen.fade(ghost, as: "c", in: screen.shownFrame(of: row).frame, duration: 0.4)
        mouse(0, 150, 100, 1, 0, 0)
        mouse(2, 150, 100, 0, 1, 0)
        settle(screen)
        XCTAssertEqual(events, ["drag false", "drag true"])
    }

    func testAPressInAChildCancelsAParentDragButKeepsItsLanding() throws {
        let window = try open("""
        VStack(spacing: 0) {
            for row in ["a", "b"] key row {
                Rect().frame(width: 200, height: 40).id(row).onLongPress { emit("hold") }
            }.onMove { emit("move", from, to) }
            Media("screen:child").frame(width: 200, height: 120)
        }
        """)
        let child = try open("Rect().fillWidth().fillHeight().onTap { emit(\"child\") }")
        window.embedded = { $0 == "screen:child" ? child : nil }
        settle(window)
        hold(Desktop.screen, window) { Desktop.screen = $0 }
        mouse(1, 100, 20, 0, 1, 0)
        mouse(1, 100, 100, 0, 1, 0)
        settle(window)
        mouse(2, 100, 100, 0, 1, 0)
        XCTAssertEqual(take(), ["child"])
        for landing in [false, true] {
            mouse(1, 100, 20, 0, 1, 0)
            mouse(0, 100, 60, 1, 0, 0)
            XCTAssertTrue(window.isLiftingRow)
            if landing { mouse(2, 100, 60, 0, 1, 0) }
            mouse(1, 100, 100, 0, 1, 0)
            XCTAssertEqual(window.rustHoldsRow, landing)
            mouse(2, 100, 100, 0, 1, 0)
            settle(window)
            XCTAssertEqual(take(), landing ? ["child", "move 0 1"] : ["child"])
        }
    }

    func testARowOfAnEmbeddedScreenMovesAndCancels() throws {
        let window = try open("VStack(spacing: 0) { Rect().frame(width: 200, height: 40); Media(\"screen:child\").frame(width: 200, height: 160) }")
        let child = try open(Self.list)
        window.embedded = { $0 == "screen:child" ? child : nil }
        settle(window)
        press(window, 100, 60)
        drag(window, 100, 100)
        XCTAssertTrue(window.takes("escape", modifiers: 0))
        release(window, 100, 100)
        settle(window)
        XCTAssertEqual(events, [])
        press(window, 100, 60)
        drag(window, 100, 100)
        release(window, 100, 100)
        settle(window)
        XCTAssertEqual(events, ["move 0 1"])
    }
}

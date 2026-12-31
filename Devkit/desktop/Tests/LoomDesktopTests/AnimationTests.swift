@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

extension Screen {
    @discardableResult
    func draw(_ time: Double, _ changes: [String: Value] = [:], in viewport: CGSize? = nil) -> Double? {
        show(changes)
        frame(viewport ?? size, scale: 1, time: time)
        return hostedPage?.nextWake
    }
    func look(_ id: String) throws -> RustHostedPage.Presentation { try XCTUnwrap(hostedPage?.presentation(id), id) }
    @discardableResult
    func paint(_ time: Double, _ changes: [String: Value] = [:], turning: Bool = false) throws -> (look: RustHostedPage.Presentation, wake: Double?) {
        if turning { XCTAssertTrue(send("turn")) }
        let wake = draw(time, changes)
        return (try look("box"), wake)
    }
    func show(_ rows: [Int]) { runtime.set("rows", .list(rows.map(Value.int))) }
    func scroll(_ e: Element, to offset: CGFloat) { apply(offset, to: e) }
}

final class AnimationTests: ScreenTestCase {
    private static let turns = "state on = false\nstate gone = false\non turn() { withAnimation(1) { on = !on } }\n"

    private func requests(_ stage: Screen, _ draw: () throws -> Void) rethrows -> [String: CGSize] {
        var asked: [String: CGSize] = [:]
        stage.images.host = { name, size in asked[name] = size; return HostPicture(id: 0) }
        try draw()
        return asked
    }

    func testAPictureIsAskedForInItsLastSizeWhileItsViewResizes() throws {
        let stage = try make(Self.turns + """
        ZStack(alignment: .topLeading) {
            Image("image").padding(h: 6, v: 2).frame(width: on ? 160 : 40, height: 40).id("box")
            Media("media").padding(4).frame(width: 60, height: on ? 30 : 90)
        }.fillWidth().fillHeight()
        """)
        for start in [1.0, 5.0] {
            let before = requests(stage) { stage.draw(start) }
            XCTAssertEqual(before.count, 2)
            let during = try [requests(stage) { try stage.paint(start + 1, turning: true) }] + [0.25, 0.5, 0.9].map { step in try requests(stage) { try stage.paint(start + 1 + step) } }
            let width = try stage.paint(start + 1.95).look.frame.width
            XCTAssertTrue(width > 28 && width < 148)
            let last = requests(stage) { stage.draw(start + 3) }
            XCTAssertNotEqual(before["image"], last["image"])
            XCTAssertNotEqual(before["media"], last["media"])
            for step in during { XCTAssertEqual(step, last) }
        }
    }

    func testAPictureIsNotAskedForInASizeThatWillNotBeSeen() throws {
        let stage = try make(Self.turns + """
        ZStack(alignment: .topLeading) {
            Image("leaves").padding(h: 6, v: 2).frame(width: on ? 80 : 40, height: 40).cornerRadius(on ? 8 : 2).margin(leading: on ? 400 : 0)
            Media("scrolls").frame(width: on ? 90 : 60, height: 30).offset(y: on ? -300 : 20)
            Image("stays").frame(width: on ? 80 : 40, height: 40).margin(leading: on ? 230 : 0)
        }.fillWidth().fillHeight()
        """)
        func widths(_ draw: () -> Void) -> [String: CGFloat] { requests(stage, draw).mapValues(\.width) }
        let small: [String: CGFloat] = ["leaves": 28, "scrolls": 60, "stays": 40]
        XCTAssertEqual(widths { stage.draw(0) }, small)
        XCTAssertTrue(stage.send("turn"))
        for time in [1, 1.05, 1.1] { XCTAssertEqual(widths { stage.draw(time) }, ["leaves": 28, "scrolls": 60, "stays": 80]) }
        XCTAssertEqual(widths { stage.draw(3) }, ["stays": 80])
        XCTAssertEqual(widths { stage.draw(4, in: CGSize(width: 500, height: 200)) }, ["leaves": 68, "stays": 80])
        XCTAssertTrue(stage.send("turn"))
        stage.draw(5, in: CGSize(width: 200, height: 200))
        for time in [5.9, 7] { XCTAssertEqual(widths { stage.draw(time) }, small) }
    }
}

@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import LoomNavigation
import LoomUI
import XCTest

final class CubeTests: XCTestCase {
    private struct Side {
        let t: Affine
        let alpha: Double
    }

    private let size = CGSize(width: 200, height: 200)

    private func open(_ faces: String = "", cube: String = "[\"progress\": p, \"direction\": way, \"settle\": settle]", frame: String = "width: 100, height: 40") throws -> Screen {
        let faces = faces.isEmpty ? "Media(\"one\").frame(\(frame)).onTap { emit(\"one\") }\nMedia(\"two\").frame(\(frame)).onTap { emit(\"two\") }" : faces
        let source = """
        state p = 0.0
        state way = "right"
        state settle = false
        state on = true
        ZStack {
            ZStack {
                \(faces)
            }.frame(\(frame)).cube(on ? \(cube) : nil)
        }.frame(width: 200, height: 200)
        """
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: [:])
        screen.clock.uptime = { 0 }
        return screen
    }

    private func drawn(_ screen: Screen, at time: Double = 0) -> [String: Side] {
        screen.frame(size, scale: 1, time: time)
        guard let art = screen.hostedPage?.presentedArt() else { XCTFail("Missing cube faces"); return [:] }
        return art.reduce(into: [:]) { $0[$1.name] = Side(t: $1.place, alpha: $1.opacity) }
    }

    func testAClickReachesTheVisibleFace() throws {
        let screen = try open()
        var events: [String] = []
        screen.hear { name, _ in events.append(name) }
        func click(_ x: Double) -> [String] {
            events = []
            screen.click(CGPoint(x: x, y: 100))
            return events
        }
        _ = drawn(screen)
        XCTAssertEqual(click(100), ["one"])
        screen.show(["p": .double(0.25)])
        _ = drawn(screen, at: 1)
        XCTAssertEqual(click(60), ["two"])
        XCTAssertEqual(click(120), ["one"])
        screen.show(["p": .double(1)])
        _ = drawn(screen, at: 2)
        XCTAssertEqual(click(100), ["two"])
    }

    func testFacesInsideTransparentWrappersShareOneLookup() throws {
        let screen = try open("Group { Media(\"one\").frame(width: 100, height: 40) }\nif on { Media(\"two\").frame(width: 100, height: 40) }")
        XCTAssertEqual(Array(drawn(screen).keys), ["one"])
        screen.show(["p": .double(0.5)])
        let middle = drawn(screen, at: 1)
        XCTAssertEqual(Set(middle.keys), ["one", "two"])
        XCTAssertEqual(try XCTUnwrap(middle["one"]).alpha, 0.5, accuracy: 1e-6)
        XCTAssertEqual(try XCTUnwrap(middle["two"]).alpha, 0.5, accuracy: 1e-6)
    }

    private final class HostedPage: LoomHostFramedControl {
        let view = LoomHostView(frame: .zero)
        var mountHost: LoomHost { view }
        init(_ color: LoomColor) { view.backgroundColor = color }
        func update(_ element: Element, theme: LoomTheme, animated: Bool) {}
        func slotChanged(_ frame: CGRect) { view.frame = frame }
    }

    func testDesktopStageCollectsHostedStoryPagesFollowingCube() throws {
        DesktopStage.install()
        defer { Desktop.leaveStage() }
        prepareDesktopText()
        hold(Desktop.drawsFrames, true) { Desktop.drawsFrames = $0 }
        var clock = LoomHostMotion.now()
        LoomHostMotion.now = { clock }
        let stageSize = CGSize(width: 900, height: 700)
        let window = LoomViewWindow(size: stageSize)
        let doc = try LoomCompiler.compile("""
        state progress = 0.0
        state settle = true
        ZStack(alignment: .topLeading) {
            for page in ["a", "b"] key page {
                Media("page:" + page).frame(width: 900, height: 700).backface(false)
            }
        }.frame(width: 900, height: 700).cube(["progress": progress, "direction": "left", "settle": settle, "box": [270, 20, 360, 640]])
        """)
        let view = LoomView(document: doc, frame: window.root.bounds, media: { element, _ in
            HostedPage(element.style.image == "page:a" ? .loomSRGB(red: 1, green: 0, blue: 0, alpha: 1) : .loomSRGB(red: 0, green: 0, blue: 1, alpha: 1))
        }, trust: .app)
        window.root.addSubview(view)
        let stage = try DesktopStage(window, title: "Stories")
        stage.show()
        stage.arrange(in: stageSize, scale: 1, time: clock)
        view.updateNow()
        func placedPages() -> [[String: Value]] {
            stage.draw(in: stageSize, at: clock)
            return (stage.screen.runtime.value(of: "views")?.asList ?? []).compactMap(\.fields).filter { !($0["fill"]?.asString ?? "").isEmpty && $0["hosts"] == .bool(false) }
        }
        let start = placedPages()
        XCTAssertEqual(start.count, 1)
        let startFirst = try XCTUnwrap(start.first)
        XCTAssertEqual(startFirst["scaleX"]?.asDouble ?? 0, 1, accuracy: 1e-4)
        XCTAssertEqual(startFirst["opacity"]?.asDouble ?? 0, 1, accuracy: 1e-4)

        view.runtime.set("settle", .bool(false))
        view.runtime.set("progress", .double(0.5))
        view.updateNow()
        let mid = placedPages()
        XCTAssertEqual(mid.count, 2)
        for item in mid {
            XCTAssertLessThan(item["scaleX"]?.asDouble ?? 1, 0.85)
            XCTAssertEqual(item["opacity"]?.asDouble ?? 0, 0.5, accuracy: 1e-4)
        }

        view.runtime.set("settle", .bool(true))
        view.runtime.set("progress", .double(1.0))
        view.updateNow()
        XCTAssertTrue(LoomHostMotion.isRunning(in: window))
        clock += 0.1
        XCTAssertEqual(placedPages().count, 2)
        clock += 0.2
        let end = placedPages()
        XCTAssertEqual(end.count, 1)
        let endFirst = try XCTUnwrap(end.first)
        XCTAssertNotEqual(startFirst["fill"], endFirst["fill"])
        XCTAssertEqual(endFirst["scaleX"]?.asDouble ?? 0, 1, accuracy: 1e-4)
        XCTAssertEqual(endFirst["opacity"]?.asDouble ?? 0, 1, accuracy: 1e-4)
        XCTAssertEqual(LoomHostMotion.isRunning(in: window), LoomHostMotion.isRunning(in: LoomViewWindow(size: stageSize)))
    }
}

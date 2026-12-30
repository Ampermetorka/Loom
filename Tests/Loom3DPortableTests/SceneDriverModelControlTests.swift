import Foundation
@testable import Loom3D
import LoomCompiler
@testable import LoomCore
import LoomModelPayload
import LoomUI
import XCTest

final class SceneDriverModelControlTests: XCTestCase {
    private final class Models: LoomModelAssetSource {
        let modelAssetScope = UUID().uuidString
        let data = DemoCharacter3D.payload().encoded()

        func modelPayloadData(named name: String) -> Data? { name == "hero.glb" ? data : nil }
    }

    private final class Stage {
        let document: Document
        lazy var runtime = LoomTestPage(document: document, libraries: libraries, trust: .app)
        let models = Models()
        var drivers: [SceneDriver3D] = []
        var events: [[Value]] = []
        var redraws = 0
        lazy var libraries = SceneDriver3D.installingPhysics(in: .standard, for: document, scenes: { [weak self] in
            self?.drivers ?? []
        }, redraw: { [weak self] in self?.redraws += 1 })

        init(_ body: String) throws {
            document = try LoomCompiler.compile("""
            import g3d
            state frozen = false
            on inspect() {
                emit("model", g3d.clips("hero"), g3d.joints("hero"), g3d.jointPosition("hero", "rightHand"))
            }
            on jump() { g3d.play("hero", "jump", false, 0, 1) }
            on walk() { g3d.play("hero", "walk") }
            on locate() { emit("orb", g3d.position("orb")) }
            on freeze() { g3d.stop("hero") }
            on rate(value) { g3d.setSpeed("hero", value) }
            on seek(value) { g3d.setTime("hero", value) }
            \(body)
            """)
            sync()
        }

        func sync() {
            var nodes: [Element] = []
            runtime.sceneRoot.forEachInSubtree { if $0.kind == .scene3D { nodes.append($0) } }
            for (i, element) in nodes.enumerated() {
                if drivers.count == i {
                    drivers.append(SceneDriver3D(trust: .app, models: models, handlers: ["animationEvent"], animationEventParameters: 3) { [weak self] _, args in
                        self?.events.append(args)
                    })
                }
                element.frame = CGRect(x: 0, y: 0, width: 96, height: 96)
                drivers[i].sync(element, primary: i == 0)
            }
        }

        func joint(_ name: String, on id: String = "hero") -> Value {
            libraries.callPure("g3d.jointPosition", [.string(id), .string(name)])
        }
    }

    private func scene(_ model: String) -> String {
        """
        Scene3D(camera: .ortho(size: 4, position: [0, 1.5, 10], target: [0, 1.5, 0]), paused: frozen, shadows: false) {
            \(model)
        }.frame(width: 96, height: 96)
        """
    }

    func testSeekingWhilePausedMovesAnAttachmentWithoutReplayingSkippedMarkers() throws {
        let stage = try Stage(scene("""
        Model("hero.glb").events(["jump": [[0, "ready"]]]).id("hero")
        Mesh(.sphere).size(0.1).attach(to: "hero", joint: "rightHand").id("orb")
        """))
        let driver = try XCTUnwrap(stage.drivers.first)
        stage.runtime.set("frozen", .bool(true))
        stage.sync()
        stage.runtime.handle("jump")
        XCTAssertTrue(driver.draw(width: 96, height: 96))
        XCTAssertFalse(driver.wantsClock)
        let standing = driver.pixels
        driver.advance(0.1)
        XCTAssertEqual(driver.scene.time, 0)
        stage.runtime.handle("freeze")
        stage.runtime.handle("seek", [.double(0.375)])
        let hand = stage.joint("rightHand")
        XCTAssertTrue(driver.draw(width: 96, height: 96))
        XCTAssertFalse(driver.pixels == standing)
        let orb = try XCTUnwrap(driver.scene.node("orb")).worldPosition
        XCTAssertEqual(hand, .list([orb.x, orb.y, orb.z].map(Scene3DModel.rounded)))
        XCTAssertGreaterThan(orb.y, 2)
        stage.runtime.set("frozen", .bool(false))
        stage.sync()
        stage.runtime.handle("rate", [.int(1)])
        XCTAssertTrue(driver.draw(width: 96, height: 96))
        XCTAssertFalse(driver.wantsClock)
        XCTAssertEqual(stage.events, [["ready", "hero", "jump"]])
    }

    func testAQueryAfterACommandInAPausedSceneSeesTheAttachedModelMove() throws {
        let stage = try Stage(scene("""
        Model("hero.glb").id("hero")
        Model("hero.glb").attach(to: "hero", joint: "rightHand").id("rider")
        Mesh(.sphere).size(0.1).attach(to: "hero", joint: "rightHand").id("orb")
        """))
        let driver = try XCTUnwrap(stage.drivers.first)
        stage.runtime.set("frozen", .bool(true))
        stage.sync()
        XCTAssertTrue(driver.draw(width: 96, height: 96))
        func places() -> [Value] { [stage.joint("hips", on: "rider"), stage.libraries.callPure("g3d.position", [.string("orb")])] }
        let resting = places()
        XCTAssertTrue(stage.runtime.handle("jump"))
        stage.runtime.handle("seek", [.double(0.375)])
        let moved = places()
        for (before, after) in zip(resting, moved) { XCTAssertNotEqual(before, after) }
        XCTAssertTrue(driver.draw(width: 96, height: 96))
        XCTAssertEqual(places(), moved)
        XCTAssertFalse(driver.wantsClock)
        XCTAssertFalse(driver.draw(width: 96, height: 96))
    }

    func testBeforeTheFirstFrameOnlyTheModelThatStaysKeepsItsMarker() throws {
        let stage = try Stage("""
        state source = "hero.glb"
        \(scene("""
        Model(source).play("jump").events(["jump": [[0, "old"]]]).id("hero")
        Model("hero.glb").play("jump").events(["jump": [[0, "other"]]]).id("partner")
        """))
        """)
        let driver = try XCTUnwrap(stage.drivers.first)
        XCTAssertNotEqual(stage.joint("hips"), .null)
        XCTAssertTrue(stage.events.isEmpty)
        stage.runtime.set("source", .string("missing.glb"))
        stage.sync()
        XCTAssertTrue(driver.draw(width: 96, height: 96))
        XCTAssertEqual(stage.events, [["other", "partner", "jump"]])
    }

    func testStoppingAModelDoesNotStopWindInTheSameScene() throws {
        let stage = try Stage(scene("""
        Model("hero.glb").id("hero")
        Mesh(.box).position([0, 1.5, 0]).sway(wind: true).id("plant")
        """))
        let driver = try XCTUnwrap(stage.drivers.first)
        XCTAssertTrue(driver.draw(width: 96, height: 96))
        stage.runtime.handle("walk")
        driver.advance(0.1)
        XCTAssertTrue(driver.draw(width: 96, height: 96))
        let plant = try XCTUnwrap(driver.scene.node("plant"))
        let tilt = plant.sway.tilt
        stage.runtime.handle("freeze")
        XCTAssertTrue(driver.draw(width: 96, height: 96))
        XCTAssertTrue(driver.wantsClock)
        driver.advance(0.1)
        XCTAssertNotEqual(plant.sway.tilt, tilt)
    }
}

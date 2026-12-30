@testable import Loom3D
import Loom3DPhysics
import LoomCore
import LoomSIMD
import XCTest

final class ScenePhysics3DTests: XCTestCase {
    func testStaticBodiesFollowTheDocumentAndKinematicBodiesPush() throws {
        let stage = try SceneStage("""
        state wall = 0
        state paddle = -3
        Scene3D(camera: .ortho(size: 10), gravity: [0, 0, 0]) {
            Mesh(.box).size([1, 2, 4]).position([wall, 1, 0]).body3d(.static).id("wall")
            Mesh(.box).size([0.5, 1, 1]).position([paddle, 0.5, 0]).animation(0.5).body3d(.kinematic).id("paddle")
            Mesh(.sphere).size(1).position([-1.5, 0.5, 0]).body3d(.dynamic).id("ball")
        }.frame(height: 300)
        """)
        let wall = try stage.node("wall")
        XCTAssertFalse(wall.driven)
        try stage.set("wall", .int(5))
        let w = try XCTUnwrap(stage.physics).world.position(wall.body)
        XCTAssertEqual(w.x, 5, accuracy: 1e-4, "a static body moves with its node")
        try stage.set("paddle", .int(-1))
        stage.run(1)
        let ball = try stage.node("ball")
        XCTAssertGreaterThan(ball.worldPosition.x, -1, "the kinematic paddle, tweened by the document, pushes the ball")
    }

    func testStaticBodiesFollowTheirAnimatedNode() throws {
        let stage = try SceneStage("""
        state wall = 0
        Scene3D(camera: .ortho(size: 10), gravity: [0, 0, 0]) {
            Mesh(.box).size([1, 2, 4]).position([wall, 1, 0]).animation(0.5).body3d(.static).id("wall")
        }.frame(height: 300)
        """)
        let wall = try stage.node("wall")
        let world = try XCTUnwrap(stage.physics).world
        try stage.set("wall", .int(5))
        stage.run(0.25)
        XCTAssertGreaterThan(wall.worldPosition.x, 0.5)
        XCTAssertLessThan(wall.worldPosition.x, 4.5)
        XCTAssertEqual(world.position(wall.body).x, wall.worldPosition.x, accuracy: 1e-3, "the collider moves with the drawn node")
        stage.run(0.75)
        XCTAssertEqual(wall.worldPosition.x, 5, accuracy: 1e-3)
        XCTAssertEqual(world.position(wall.body).x, 5, accuracy: 1e-3, "the collider ends where the node ends")
        XCTAssertEqual(try XCTUnwrap(stage.physics).staticTweens, 0)
    }

    func testStaticBodyRecreatedDuringAnimationFollowsItsNode() throws {
        let stage = try SceneStage("""
        state open = false
        Scene3D(camera: .ortho(size: 10), gravity: [0, 0, 0]) {
            Mesh(.box).size([1, 2, open ? 6 : 4]).position([open ? 5 : 0, 1, 0]).animation(0.5).body3d(.static).id("door")
        }.frame(height: 300)
        """)
        try stage.set("open", .bool(true))
        stage.run(1)
        let door = try stage.node("door")
        XCTAssertEqual(door.worldPosition.x, 5, accuracy: 1e-3)
        XCTAssertEqual(try XCTUnwrap(stage.physics).world.position(door.body).x, 5, accuracy: 1e-3)
    }
}

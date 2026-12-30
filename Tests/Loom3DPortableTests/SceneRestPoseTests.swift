import Foundation
@testable import Loom3D
import LoomCore
import LoomSIMD
import XCTest

final class SceneRestPoseTests: XCTestCase {
    private func graph(_ count: Int) throws -> SceneStage {
        let stage = try SceneStage(nodes: "Mesh(.box)")
        let element = try XCTUnwrap(stage.scene.nodes.first?.element)
        stage.scene.nodes = (0..<count).map { i in
            let n = Node3D(element)
            n.id = "n\(i)"
            n.kind = i < 2 ? .group : .mesh
            n.parent = i < 2 ? -1 : i % 2
            n.mesh = i < 2 ? nil : MeshEntry(Primitives.box())
            n.shownPos = F3(Float(i), Float(i % 3), -Float(i) * 0.25)
            n.shownRot = F3(Float(i * 7), Float(i * 11), Float(i))
            n.shownScl = F3(1, Float(i % 3 + 1), 0.5)
            n.size = F3(0.5, 1, 2)
            return n
        }
        stage.scene.ids = Dictionary(uniqueKeysWithValues: stage.scene.nodes.enumerated().map { ($0.element.id, $0.offset) })
        return stage
    }

    private func bits(_ x: F3) -> [UInt32] { [x.x.bitPattern, x.y.bitPattern, x.z.bitPattern] }
    private func bits(_ x: F4) -> [UInt32] { [x.x.bitPattern, x.y.bitPattern, x.z.bitPattern, x.w.bitPattern] }
    private func bits(_ x: M4) -> [UInt32] { bits(x.columns.0) + bits(x.columns.1) + bits(x.columns.2) + bits(x.columns.3) }
    private func snapshot(_ scene: Scene3DModel) -> [[UInt32]] {
        let nodes: [[UInt32]] = scene.nodes.map { n in
            var fields = bits(n.localMatrix)
            fields += bits(n.world)
            fields += bits(n.instance)
            fields += bits(n.lo)
            fields += bits(n.hi)
            fields += [n.shown ? 1 : 0, n.hasBounds ? 1 : 0]
            return fields
        }
        return nodes + [[scene.moving ? 1 : 0, scene.tweening ? 1 : 0, scene.animatingModels ? 1 : 0]]
    }

    func testCrossAttachmentAndBrokenPhysicsRestPoseMatchesRecomputation() throws {
        let cached = try graph(8)
        let fresh = try graph(8)
        let a = cached.scene, b = fresh.scene
        func change(_ update: (Scene3DModel) -> Void) { update(a); update(b) }
        func compare(_ label: String, file: StaticString = #filePath, line: UInt = #line) {
            for n in b.nodes {
                let position = n.shownPos
                n.shownPos = position
            }
            a.update(dt: 0)
            b.update(dt: 0)
            XCTAssertEqual(snapshot(a), snapshot(b), label, file: file, line: line)
        }

        for _ in 0..<2 { compare("warm rest") }
        change { $0.nodes[1].driven = true; $0.nodes[1].bodyPos = F3(5, 4, 3); $0.nodes[1].physicsBroken = true }
        compare("broken driven parent")
        change { $0.nodes[1].physicsBroken = false; $0.nodes[1].driven = false }
        compare("no longer driven")
        change { scene in
            scene.ids = Dictionary(uniqueKeysWithValues: scene.nodes.enumerated().map { ($0.element.id, $0.offset) })
            scene.hasCrossAttachments = true
            scene.nodes[5].attachTargetId = scene.nodes[2].id
        }
        compare("cross-node attachment")
        change { $0.nodes[2].shownPos += F3(3, -1, 4) }
        compare("attachment target moves")
        change { $0.nodes[5].attachTargetId = ""; $0.hasCrossAttachments = false }
        compare("attachment removed")
        compare("rest after complex bypass")
    }
}

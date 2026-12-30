import Foundation
@testable import Loom3D
import LoomCompiler
@testable import LoomCore
import LoomModelPayload
import LoomUI
import XCTest

final class SceneDriverModelTests: XCTestCase {
    private final class Models: LoomModelAssetSource {
        let modelAssetScope = UUID().uuidString
        let data: Data?

        init(_ data: Data?) { self.data = data }

        func modelPayloadData(named name: String) -> Data? {
            name == "driver-model.glb" ? data : nil
        }
    }

    private let red: [UInt8] = [255, 0, 0, 255]
    private let blue: [UInt8] = [0, 0, 255, 255]

    private func triangle(_ color: SIMD4<Float> = SIMD4(1, 0, 0, 1)) -> ModelPreviewPayload {
        let mesh = ModelPreviewPayload.Mesh(positions: [-1, -1, 0, 1, -1, 0, 0, 1, 0], normals: [0, 0, 1, 0, 0, 1, 0, 0, 1],
                                            texcoords: [], indices: [0, 1, 2], material: 0, name: "face")
        let material = ModelPreviewPayload.Material(color: color, metalness: 0, roughness: 1, texture: -1, lighting: .constant, isDoubleSided: false)
        return ModelPreviewPayload(meshes: [mesh], materials: [material], textures: [])
    }

    private func attach(_ driver: SceneDriver3D, modifiers: String = "") throws -> Element {
        let source = """
        Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "#0000ff", shadows: false) {
            Model("driver-model.glb")\(modifiers).id("actor")
        }.frame(width: 64, height: 64)
        """
        let runtime = LoomTestPage(document: try LoomCompiler.compile(source), trust: driver.scene.trust)
        let container = try runtime.scene3D(64)
        driver.sync(container)
        return container
    }

    private func pixel(_ trust: LoomTrust, _ models: Models? = nil, modifiers: String = "") throws -> [UInt8] {
        let driver = SceneDriver3D(trust: trust, models: models)
        let container = try attach(driver, modifiers: modifiers)
        XCTAssertTrue(driver.draw(width: 64, height: 64))
        XCTAssertFalse(driver.wantsClock)
        driver.sync(container)
        XCTAssertFalse(driver.draw(width: 64, height: 64))
        XCTAssertEqual(Array(driver.pixels.prefix(4)), blue)
        return Array(driver.pixels.dropFirst((32 * 64 + 32) * 4).prefix(4))
    }

    func testAModelOfTheLoaderIsAskedForOnceAndDrawnWhenItArrives() throws {
        var asked: [String] = [], answer: ((Data?) -> Void)?, arrivals = 0
        Loom3D.modelLoader = { asked.append($0); answer = $1 }
        defer { Loom3D.modelLoader = nil }
        XCTAssertEqual(try pixel(.user), blue)
        XCTAssertEqual(try pixel(.app, Models(nil)), blue)
        XCTAssertEqual(asked, [])

        let driver = SceneDriver3D(trust: .app), arrived = expectation(description: "the model arrives")
        driver.modelsArrived = { arrivals += 1; arrived.fulfill() }
        let container = try attach(driver)
        func middle() -> [UInt8] { Array(driver.pixels.dropFirst((32 * 64 + 32) * 4).prefix(4)) }
        XCTAssertTrue(driver.draw(width: 64, height: 64))
        driver.sync(container)
        XCTAssertEqual(middle(), blue)
        XCTAssertEqual(asked, ["driver-model.glb"])
        try XCTUnwrap(answer)(triangle().encoded())
        wait(for: [arrived], timeout: 5)
        XCTAssertTrue(driver.draw(width: 64, height: 64))
        XCTAssertEqual(middle(), red)
        driver.sync(container)
        XCTAssertFalse(driver.draw(width: 64, height: 64))
        XCTAssertEqual(asked.count, 1)
        XCTAssertEqual(arrivals, 1)
    }
}

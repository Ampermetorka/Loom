@testable import LoomDesktop
@testable import LoomRenderer
@testable import LoomCore
import XCTest

final class VoiceBlobTests: ScreenTestCase {
    override var size: CGSize { CGSize(width: 100, height: 100) }

    private func blob(_ arguments: String) -> String { "VoiceBlob(\(arguments)).frame(width: 100, height: 100)" }

    private func shot(_ body: String, wait: Double = 1, state: [String: Value] = [:]) throws -> Data {
        let screen = try make(body, state)
        return try pictureData(screen, ["--wait", String(wait)])
    }

    func testTheDocumentsReducedMotionHoldsTheBlobStill() throws {
        let body = blob("level: 0.5, animated: true") + ".opacity(env.reduceMotion ? 1 : 0.9)", still: [String: Value] = ["env.reduceMotion": .bool(true)]
        XCTAssertEqual(try shot(body, wait: 1, state: still), try shot(body, wait: 2, state: still))
        XCTAssertNotEqual(try shot(body, wait: 1), try shot(body, wait: 2))
    }
}

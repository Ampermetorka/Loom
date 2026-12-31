@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
@testable import LoomCore
import XCTest

final class WallpaperTests: XCTestCase {
    private func patterned(_ options: String, _ modifiers: String = "", colors: String = "[\"#6080a0\", \"#6080a0\"]", prepare: (Screen) throws -> Void = { _ in }) throws -> Data {
        let folder = try temporaryFolder()
        let sample = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../media/fixtures/sample.jpg").standardizedFileURL
        try FileManager.default.copyItem(at: sample, to: folder.appendingPathComponent("stars.jpg"))
        try Data(#"{"stars": "stars.jpg"}"#.utf8).write(to: folder.appendingPathComponent("media.json"))
        let source = "ZStack { Rect().gradient(colors: \(colors), type: \"wallpaper\"\(options)).frame(width: 120, height: 100)\(modifiers) }.fillWidth().fillHeight()"
        try Data(source.utf8).write(to: folder.appendingPathComponent("wall.loom"))
        let picture = folder.appendingPathComponent("out.png")
        let options = try Options([folder.appendingPathComponent("wall.loom").path, "--media", folder.appendingPathComponent("media.json").path, "--size", "160x120", "--shot", picture.path])
        let screen = try Screen(options)
        try prepare(screen)
        XCTAssertTrue(try Desktop.run(screen, options))
        return try Data(contentsOf: picture)
    }

    func testThePatternFollowsItsOptions() throws {
        let plain = try patterned(""), mixed = try patterned(", pattern: \"stars\"")
        XCTAssertNotEqual(plain, mixed)
        XCTAssertEqual(plain, try patterned(", pattern: \"stars\", intensity: 0"))
        XCTAssertEqual(plain, try patterned(", pattern: \"missing\""))
        for options in [", intensity: 100", ", invert: true", ", patternSize: [300, 100]", ", canvas: [300, 300]"] {
            XCTAssertNotEqual(mixed, try patterned(", pattern: \"stars\"" + options), options)
        }
        XCTAssertNotEqual(mixed, try patterned(", pattern: \"stars\"", ".cornerRadius(30)"))
        XCTAssertNotEqual(mixed, try patterned(", pattern: \"stars\"", ".opacity(0.5)"))
        let turn = ".rotation3D(30, axis: \"y\")"
        let flat = try patterned(", pattern: \"missing\"", turn)
        XCTAssertNotEqual(flat, try patterned(", pattern: \"stars\"", turn))
        XCTAssertNotEqual(flat, try patterned("", turn))
        XCTAssertNotEqual(try patterned(", pattern: \"stars\"", colors: "[]"), try patterned("", ".hidden(true)"))
    }
    func testAPatternOfTheHostIsPaintedLikeAPatternOfTheDocument() throws {
        for options in ["", ", invert: true", ", patternSize: [300, 100]"] {
            var asked: [CGSize] = []
            let hosted = try patterned(", pattern: \"app:stars\"" + options) { screen in
                let images = screen.images
                guard case let .bitmap(id, scale)? = images.art("stars") else { return XCTFail("The picture isn't a bitmap") }
                images.asksHost = { $0 == "app:stars" }
                images.host = { name, size in
                    asked.append(size)
                    return name == "app:stars" ? HostPicture(id: id, scale: scale) : nil
                }
            }
            XCTAssertFalse(asked.isEmpty)
            XCTAssertEqual(hosted, try patterned(", pattern: \"stars\"" + options), options)
        }
        let pending = try patterned(", pattern: \"app:stars\"") { $0.images.asksHost = { $0 == "app:stars" } }
        XCTAssertEqual(pending, try patterned(""))
    }
}

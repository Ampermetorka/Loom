@testable import LoomDesktop
@testable import LoomRenderer
import XCTest

final class CornerTests: XCTestCase {
    func testFillAndCenterImagesRoundCornersWithoutExplicitClip() throws {
        let folder = try temporaryFolder()
        let sample = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../media/fixtures/sample.jpg").standardizedFileURL
        try FileManager.default.copyItem(at: sample, to: folder.appendingPathComponent("sample.jpg"))
        try Data(#"{"photo": "sample.jpg"}"#.utf8).write(to: folder.appendingPathComponent("media.json"))
        let svgIcon = ##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120"><rect x="0" y="0" width="120" height="120" fill="#2060c0"/></svg>"##
        try Data(svgIcon.utf8).write(to: folder.appendingPathComponent("tile.svg"))

        func render(_ name: String, mode: String, radius: Int, clip: Bool) throws -> Data {
            let page = folder.appendingPathComponent("page.loom")
            let clipMod = clip ? ".clip()" : ""
            let source = "ZStack { Image(\"\(name)\").contentMode(\"\(mode)\").frame(width: 80, height: 80).cornerRadius(\(radius))\(clipMod) }.fillWidth().fillHeight().background(\"#ffffff\")"
            try Data(source.utf8).write(to: page)
            let out = folder.appendingPathComponent(UUID().uuidString + ".png")
            let options = try Options([page.path, "--media", folder.appendingPathComponent("media.json").path, "--icons", folder.path, "--size", "120x120", "--scale", "1", "--shot", out.path])
            XCTAssertTrue(try Desktop.run(Screen(options), options))
            return try Data(contentsOf: out)
        }

        for mode in ["fill", "center"] {
            let rounded = try render("photo", mode: mode, radius: 40, clip: false)
            let clipped = try render("photo", mode: mode, radius: 40, clip: true)
            let square = try render("photo", mode: mode, radius: 0, clip: false)
            XCTAssertEqual(rounded, clipped, mode)
            XCTAssertNotEqual(rounded, square, mode)

            let svgRounded = try render("tile", mode: mode, radius: 40, clip: false)
            let svgClipped = try render("tile", mode: mode, radius: 40, clip: true)
            let svgSquare = try render("tile", mode: mode, radius: 0, clip: false)
            XCTAssertEqual(svgRounded, svgClipped, "svg " + mode)
            XCTAssertNotEqual(svgRounded, svgSquare, "svg " + mode)
        }

        for mode in ["fit", "stretch"] {
            let unclipped = try render("photo", mode: mode, radius: 40, clip: false)
            let square = try render("photo", mode: mode, radius: 0, clip: false)
            XCTAssertEqual(unclipped, square, mode)
        }
    }
}

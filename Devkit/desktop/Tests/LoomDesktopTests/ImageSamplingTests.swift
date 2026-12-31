@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class ImageSamplingTests: XCTestCase {
    private func shot(_ view: String) throws -> Data {
        let folder = try temporaryFolder()
        try XCTUnwrap(Data(base64Encoded: "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGNgYGD4//8/AAYBAv4CsjmuAAAAAElFTkSuQmCC")).write(to: folder.appendingPathComponent("two.png"))
        try XCTUnwrap(Data(base64Encoded: "iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAfElEQVR4nO2PoQ0AMBCEfv+lr6o7QAIKCbftPkZHRDRgdkREA2ZHRDRgdkREA2ZHRDRgdkREA2ZHRDRgdkREA2ZHRDRgdkREA2ZHRDRgdkREA2ZHRDRgdkREA2ZHRDRgdkREA2ZHRDRgdkREA2ZHRDRgdkREA2ZHRDRg9gdj6/SmZrPn8AAAAABJRU5ErkJggg==")).write(to: folder.appendingPathComponent("stripes.png"))
        try Data(#"{"two": "two.png", "stripes": "stripes.png"}"#.utf8).write(to: folder.appendingPathComponent("media.json"))
        try Data("ZStack { \(view) }.fillWidth().fillHeight()".utf8).write(to: folder.appendingPathComponent("page.loom"))
        let picture = folder.appendingPathComponent("out.png")
        let options = try Options([folder.appendingPathComponent("page.loom").path, "--media", folder.appendingPathComponent("media.json").path,
                                   "--size", "64x32", "--scale", "1", "--wait", "0.1", "--shot", picture.path])
        XCTAssertTrue(try Desktop.run(Screen(options), options))
        return try Data(contentsOf: picture)
    }

    func testNearestKeepsTheEdgesOfAnEnlargedPicture() throws {
        for view in ["Image(\"two\")", "Media(\"two\")"] {
            let source = view + ".contentMode(\"stretch\").frame(width: 64, height: 32)"
            let nearest = try shot(source + ".sampling(\"nearest\")"), linear = try shot(source)
            XCTAssertNotEqual(nearest, linear)
            XCTAssertEqual(try shot(source + ".sampling(\"linear\")"), linear)
            XCTAssertEqual(try shot(source + ".sampling(\"trilinear\")"), linear)
            XCTAssertEqual(nearest, try shot("HStack(spacing: 0) { Rect().fill(\"#000000\").frame(width: 32, height: 32); Rect().fill(\"#ffffff\").frame(width: 32, height: 32) }"))
        }
    }

    func testTrilinearAveragesASmallPicture() throws {
        let source = "Image(\"stripes\").contentMode(\"stretch\").frame(width: 16, height: 16)"
        XCTAssertEqual(try shot(source + ".sampling(\"trilinear\")"), try shot("Rect().fill(\"#404040\").frame(width: 16, height: 16)"))
        XCTAssertNotEqual(try shot(source), try shot(source + ".sampling(\"trilinear\")"))
    }

    func testNearestAtNonPowerOfTwoAndShrunkSizesHasOnlySourceColors() throws {
        let folder = try temporaryFolder()
        try XCTUnwrap(Data(base64Encoded: "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGNgYGD4//8/AAYBAv4CsjmuAAAAAElFTkSuQmCC")).write(to: folder.appendingPathComponent("two.png"))
        try XCTUnwrap(Data(base64Encoded: "iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAfElEQVR4nO2PoQ0AMBCEfv+lr6o7QAIKCbftPkZHRDRgdkREA2ZHRDRgdkREA2ZHRDRgdkREA2ZHRDRgdkREA2ZHRDRgdkREA2ZHRDRgdkREA2ZHRDRgdkREA2ZHRDRgdkREA2ZHRDRgdkREA2ZHRDRgdkREA2ZHRDRg9gdj6/SmZrPn8AAAAABJRU5ErkJggg==")).write(to: folder.appendingPathComponent("stripes.png"))
        try Data(#"{"two": "two.png", "stripes": "stripes.png"}"#.utf8).write(to: folder.appendingPathComponent("media.json"))
        let cases: [(String, Int, Int, Set<UInt32>)] = [
            ("Image(\"two\").contentMode(\"stretch\").frame(width: 90, height: 30).sampling(\"nearest\")", 90, 30, [0x000000ff, 0xffffffff]),
            ("Media(\"two\").contentMode(\"stretch\").frame(width: 90, height: 30).sampling(\"nearest\")", 90, 30, [0x000000ff, 0xffffffff]),
            ("Image(\"stripes\").contentMode(\"stretch\").frame(width: 30, height: 30).sampling(\"nearest\")", 30, 30, [0x000000ff, 0xffffffff]),
        ]
        for (index, item) in cases.enumerated() {
            let page = folder.appendingPathComponent("case\(index).loom")
            let picture = folder.appendingPathComponent("case\(index).png")
            try Data("ZStack { \(item.0) }.fillWidth().fillHeight()".utf8).write(to: page)
            let options = try Options([page.path, "--media", folder.appendingPathComponent("media.json").path,
                                       "--size", "\(item.1)x\(item.2)", "--scale", "1", "--wait", "0", "--shot", picture.path])
            XCTAssertTrue(try Desktop.run(Screen(options), options))
            let decoded = try XCTUnwrap(TestPNG.decode(try Data(contentsOf: picture)))
            var found: Set<UInt32> = []
            for i in stride(from: 0, to: decoded.rgba.count, by: 4) {
                let rgba = UInt32(decoded.rgba[i]) << 24 | UInt32(decoded.rgba[i + 1]) << 16 | UInt32(decoded.rgba[i + 2]) << 8 | UInt32(decoded.rgba[i + 3])
                found.insert(rgba)
            }
            XCTAssertEqual(found, item.3)
        }
    }
}

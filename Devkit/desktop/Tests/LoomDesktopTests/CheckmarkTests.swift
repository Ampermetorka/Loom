@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class CheckmarkTests: XCTestCase {
    private static let box = "Image(\"box\").checkmark(\"tick\")"

    func testTheCheckmarkIsDrawnAndMakesRoomForItself() throws {
        let folder = try temporaryFolder()
        for (name, width, height) in [("box", 16, 20), ("tick", 24, 14)] {
            try Data("<svg width=\"\(width)\" height=\"\(height)\" viewBox=\"0 0 \(width) \(height)\"><path d=\"M2 2H9V9H2Z\" fill=\"#00aa44\"/></svg>".utf8).write(to: folder.appendingPathComponent("\(name).svg"))
        }
        let images = try Images(icons: folder, media: nil), type = Typesetter(palette: try Palette(file: nil, name: "Day"), images: images)
        let session = LoomLayoutSession(document: try LoomCompiler.compile("ZStack { \(Self.box) }"), measurer: type)
        XCTAssertEqual(session.layout(in: CGSize(width: 100, height: 100)).children.first?.frame.size, CGSize(width: 24, height: 20))

        func shot(_ view: String) throws -> Data {
            let page = folder.appendingPathComponent("page.loom"), file = folder.appendingPathComponent("shot.png")
            try Data("ZStack { \(view) }".utf8).write(to: page)
            let options = try Options([page.path, "--icons", folder.path, "--size", "40,40", "--shot", file.path])
            XCTAssertTrue(try Desktop.run(Screen(options), options))
            return try Data(contentsOf: file)
        }
        let room = ".frame(width: 24, height: 20)", plain = try shot("Image(\"box\")" + room)
        XCTAssertEqual(try shot("\(Self.box).selected(false)" + room), plain)
        XCTAssertNotEqual(try shot("\(Self.box).selected(true)" + room), plain)
        let pair = "Image(\"box\") Image(\"tick\")", on = "\(Self.box).selected(true)", small = ".frame(width: 10, height: 10)"
        for view in [on, on + small, on + ".frame(width: 36, height: 36)", on + ".frame(width: 36, height: 36).clip()"] {
            XCTAssertEqual(try shot(view), try shot(pair), view)
        }
        XCTAssertNotEqual(try shot(on + small + ".clip()"), try shot(pair))
        let symbol = ".symbol(size: 12).frame(width: 36, height: 36)"
        XCTAssertEqual(try shot(on + symbol), try shot("Image(\"box\")\(symbol) Image(\"tick\")\(symbol)"))
        XCTAssertFalse(GlassHost.capturing)
    }
}

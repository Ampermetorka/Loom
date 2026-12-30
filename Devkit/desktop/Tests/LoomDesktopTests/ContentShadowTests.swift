@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import XCTest

final class ContentShadowTests: PictureTestCase {
    private func shadow(_ path: String = "", opacity: Double = 1) -> String { ".shadow(color: \"#000000\", radius: 3, x: 0, y: 4, opacity: \(opacity)\(path))" }

    func testAShadowFollowsTheContentOnlyWhereAsked() throws {
        for view in ["Text(\"Glow\").font(24)", "ZStack { Circle().fill(\"red\").frame(width: 20, height: 20) }.frame(width: 60, height: 40)"] {
            let plain = try shot(view), box = try shot(view + shadow()), content = try shot(view + shadow(", path: false"))
            XCTAssertEqual(Set([plain, box, content]).count, 3, view)
            XCTAssertEqual(box, try shot(view + shadow(", path: true")), view)
            XCTAssertEqual(plain, try shot(view + shadow(", path: false", opacity: 0)), view)
        }
    }
}

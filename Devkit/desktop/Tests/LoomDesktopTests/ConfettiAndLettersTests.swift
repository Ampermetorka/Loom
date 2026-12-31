@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
@testable import LoomCore
import XCTest

final class ConfettiAndLettersTests: DesktopTextTestCase {

    override var size: CGSize { CGSize(width: 320, height: 240) }
    override var holdsClock: Bool { true }

    func testLettersPreserveWrapRTLAndRichStyles() throws {
        func frames(_ text: String) throws -> [CGRect] {
            let screen = try open("""
            import p2d
            Physics(gravity: [0, 1500]) {
                \(text).letters().id("msg")
            }.frame(width: 320, height: 240)
            """)
            var reply = try XCTUnwrap(screen.hostedPage?.observe([.string("physicalLetters"), .string("msg")]))
            return try XCTUnwrap(reply.items(minimum: 32) { $0.rect() })
        }
        let wrapped = try frames(#"Text("one two three four").font(20).frame(width: 90).lineLimit(0)"#)
        XCTAssertGreaterThan(Set(wrapped.map { $0.midY.rounded() }).count, 1)
        let centers = try frames(#"Text("مرحبا").font(22)"#).map(\.midX)
        XCTAssertEqual(centers.count, 5)
        XCTAssertEqual(centers, centers.sorted(by: >))
        XCTAssertEqual(try frames(#"Text { Span("Hi").background(.red) }.font(20)"#).count, 2)
    }
}

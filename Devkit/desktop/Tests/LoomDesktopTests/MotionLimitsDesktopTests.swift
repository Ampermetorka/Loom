@testable import LoomDesktop
@_spi(PixelProof) @testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class MotionLimitsDesktopTests: XCTestCase {
    func testTheScreenSetsTheLimitsOfItsTrust() throws {
        let size = CGSize(width: 100, height: 100)
        for (trust, limits) in [(LoomTrust.untrusted, LoomMotionLimits.untrusted), (.user, .trusted), (.app, .trusted)] {
            let screen = try Screen(document: LoomCompiler.compile("Text(\"a\")", trust: trust), title: "", size: size, state: [:], trust: trust)
            screen.frame(size, scale: 1, time: 0)
            XCTAssertEqual(LoomMotionLimits.of(screen.trust), limits, "\(trust)")
            let source = #"Rect().frame(width: 40, height: 40).keyframes(opacity: [1, 0.5], duration: 60, curve: "linear")"#
            let track = try Screen(document: LoomCompiler.compile(source, trust: trust), title: "", size: size, state: [:], trust: trust)
            track.clock.useRecordedTime()
            track.frame(size, scale: 1, time: 0)
            XCTAssertNotNil(track.hostedPage?.nextWake)
            track.frame(size, scale: 1, time: 11)
            XCTAssertEqual(track.hostedPage?.nextWake == nil, trust == .untrusted, "\(trust)")
        }
    }
}

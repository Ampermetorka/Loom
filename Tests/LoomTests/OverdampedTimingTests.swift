import LoomCoreAnimation
import XCTest
#if os(macOS)
import AppKit
import QuartzCore
#endif

final class OverdampedTimingTests: XCTestCase {
    private let timing = LoomAnimationTiming(kind: .spring(mass: 3, stiffness: 1000, damping: 500, springDuration: 0.5), duration: 0.3, delay: 0)

    #if os(macOS)
    @MainActor
    func testRemappedSpringAgainstPresentationLayer() throws {
        _ = NSApplication.shared
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 40, height: 40), styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.close() }
        let view = try XCTUnwrap(window.contentView)
        view.wantsLayer = true
        let host = try XCTUnwrap(view.layer)
        let layer = CALayer()
        layer.frame = view.bounds
        layer.speed = 0
        layer.timeOffset = 1
        host.addSublayer(layer)
        window.orderFront(nil)
        let spring = CASpringAnimation(keyPath: "opacity")
        spring.mass = 3
        spring.stiffness = 1000
        spring.damping = 500
        spring.duration = 0.5
        spring.speed = Float(spring.duration / timing.duration)
        spring.timingFunction = CAMediaTimingFunction(name: .linear)
        spring.fromValue = 0
        spring.toValue = 1
        spring.beginTime = 1
        layer.add(spring, forKey: "opacity")
        for elapsed in [0.06, 0.12, 0.29] {
            layer.timeOffset = 1 + elapsed
            CATransaction.flush()
            let shown = try XCTUnwrap(layer.presentation())
            XCTAssertEqual(Double(shown.opacity), timing.progress(at: elapsed), accuracy: 0.001)
        }
    }
    #endif
}

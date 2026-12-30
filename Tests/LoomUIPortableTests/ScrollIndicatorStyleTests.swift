import Foundation
import LoomCore
import LoomUI
import XCTest

final class ScrollIndicatorStyleTests: XCTestCase {
    private var style: LoomScrollIndicator.Style {
        .init(width: 8, radius: 2, inset: 4, day: .loomSRGB(red: 1, green: 0, blue: 0, alpha: 1),
              night: .loomSRGB(red: 0, green: 0, blue: 1, alpha: 0.75), top: 6, bottom: 7, hoverWidth: 11, hold: 1.5, fade: 0.25)
    }

    func testStyleIsSharedByTheUIAndCore() {
        let saved = LoomUI.LoomScrollIndicator.style
        defer { LoomUI.LoomScrollIndicator.style = saved }
        LoomUI.LoomScrollIndicator.style = style
        XCTAssertEqual(LoomCore.LoomScrollIndicator.style, style)
        XCTAssertEqual(LoomScrollIndicator.color(dark: false, style: style)?.components, [1, 0, 0, 1])
        XCTAssertEqual(LoomScrollIndicator.color(dark: true, style: style)?.components, [0, 0, 1, 0.75])
        LoomCore.LoomScrollIndicator.style = nil
        XCTAssertNil(LoomUI.LoomScrollIndicator.style)
        XCTAssertNil(LoomScrollIndicator.color(dark: false, style: nil))
    }

    func testTheSkinControlsTheSharedFadeWithDefaultsWhenUnset() {
        XCTAssertEqual(LoomScrollIndicator.holdTime(style: style), 1.5)
        XCTAssertEqual(LoomScrollIndicator.fadeTime(style: style), 0.25)
        XCTAssertEqual(LoomScrollIndicator.strength(age: 1, style: style), 1)
        XCTAssertEqual(LoomScrollIndicator.strength(age: 1.625, style: style), 0.5)
        XCTAssertEqual(LoomScrollIndicator.strength(age: 1.75, style: style), 0)
        XCTAssertEqual(LoomScrollIndicator.strength(age: 1.15, style: nil), LoomScroller.strength(after: 1.15))
        var defaults = style
        defaults.hold = nil
        defaults.fade = nil
        XCTAssertEqual(LoomScrollIndicator.holdTime(style: defaults), LoomScroller.hold)
        XCTAssertEqual(LoomScrollIndicator.fadeTime(style: defaults), LoomScroller.fade)
        defaults.fade = 0
        XCTAssertEqual(LoomScrollIndicator.strength(age: 0.5, style: defaults), 1)
        XCTAssertEqual(LoomScrollIndicator.strength(age: LoomScroller.hold, style: defaults), 0)
    }
}

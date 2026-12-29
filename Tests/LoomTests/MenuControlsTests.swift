import Foundation
import LoomCore
import XCTest

final class MenuControlsTests: XCTestCase {
    func testASliderIsReadWithItsLimitsAndIcons() throws {
        XCTAssertNil(LoomMenuSlider.parse(.record(["min": .double(2), "max": .double(1)])))
        let slider = try XCTUnwrap(LoomMenuSlider.parse(.record([
            "min": .double(0.2), "max": .double(2.5), "mid": .double(1.0), "value": .double(1.0),
            "icon": .string("menu_speed"), "mutedIcon": .string("menu_muted"), "onChange": .string("rateChanged")
        ])))
        XCTAssertTrue(slider.isSpeed)
        XCTAssertEqual(slider.iconOff, "menu_muted")
        XCTAssertEqual(slider.onChange, "rateChanged")
        let volume = try XCTUnwrap(LoomMenuSlider.parse(.record(["value": .double(0.8)])))
        XCTAssertFalse(volume.isSpeed)
        XCTAssertEqual([slider.middle, volume.middle], [1, 0.5])
    }

    func testTheTilesOfAStripAreRead() {
        let tiles = LoomMenuTile.parseStrip(.list([
            .record(["id": .string("like"), "label": .string("Like"), "media": .string("emoji:like"), "size": .double(26)]),
            .record(["id": .string("star"), "image": .string("img:star")]),
            .record(["id": .string("more"), "icon": .string("menu_expand"), "size": .double(20)]),
            .record(["label": .string("empty")])
        ]))
        XCTAssertEqual(tiles.count, 3)
        XCTAssertEqual(tiles.map(\.kind), [.media, .image, .icon])
    }

    func testAnchorPlacementBubblePoseGlassEdgesAndSubtreeHelpers() throws {
        XCTAssertNil(LoomMenuAnchorPlacement.parse(["trailingAnchor": .string("")]))
        XCTAssertEqual(LoomMenuAnchorPlacement.parse(["trailingAnchor": .string("more"), "anchorX": .double(38), "anchorY": .double(30)]),
                       LoomMenuAnchorPlacement(trailingAnchor: "more", anchorX: 38, anchorY: 30))
        let size = CGSize(width: 160, height: 100)
        XCTAssertNil(LoomMenuBubble.pose(opened: nil, closed: nil, at: 1, still: false, restingRadius: 8, size: size))
        XCTAssertNil(LoomMenuBubble.pose(opened: 0, closed: 1, at: 1, still: true, restingRadius: 8, size: size))
        let stillOpen = try XCTUnwrap(LoomMenuBubble.pose(opened: 0, closed: nil, at: 0, still: true, restingRadius: 8, size: size))
        XCTAssertEqual(stillOpen.scale, 1)
        XCTAssertEqual(stillOpen.opacity, 1)
        XCTAssertFalse(stillOpen.isMoving)
        let opening = try XCTUnwrap(LoomMenuBubble.pose(opened: 1, closed: nil, at: 1, still: false, restingRadius: 8, size: size))
        XCTAssertEqual(opening.scale, Double(LoomMenuBubble.appearScale), accuracy: 1e-6)
        XCTAssertTrue(opening.isMoving)
        let light = LoomMenuPanelLook.glassEdges(dark: false), dark = LoomMenuPanelLook.glassEdges(dark: true)
        XCTAssertEqual([light.rim.alpha, dark.rim.alpha, light.hairline.alpha, dark.hairline.alpha], [0.5, 0.1, 0.2, 0.85])
        let entries = [LoomMenuEntry(title: "Disabled", enabled: false), LoomMenuEntry(title: "Hover", hovers: true)]
        XCTAssertEqual(LoomMenuSubtree.arm(1, current: nil, entries: entries, handlesHover: true), .schedule(1))
        XCTAssertEqual(LoomMenuSubtree.arm(0, current: 1, entries: entries, handlesHover: true), .cancel)
    }
}

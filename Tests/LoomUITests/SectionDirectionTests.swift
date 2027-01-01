import AppKit
import XCTest
@testable import LoomUI

final class SectionDirectionTests: LoomUITestCase {
    private final class SwipeWindow: NSWindow {
        override var mouseLocationOutsideOfEventStream: NSPoint { CGPoint(x: 200, y: 150) }
    }

    private let frame = NSRect(x: 0, y: 0, width: 400, height: 300)

    override func tearDown() {
        LoomMacPageView.setInterfaceRightToLeft(false)
        super.tearDown()
    }

    private func page() -> NSView {
        let view = NSView(frame: frame)
        view.wantsLayer = true
        return view
    }

    private func sections(_ count: Int, selected: Int = 0, rtl: Bool) -> (LoomSections, [NSView]) {
        let pages = (0..<count).map { _ in page() }
        let sections = LoomSections(frame: frame, pages: pages, selected: selected)
        if rtl { sections.userInterfaceLayoutDirection = .rightToLeft }
        let window = SwipeWindow(contentRect: frame, styleMask: [.borderless], backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        window.contentView = sections.view
        windows.append(window)
        return (sections, pages)
    }

    func testCancelledSwipeNeverRequestsASelection() throws {
        let (sections, _) = sections(2, rtl: false)
        var requests: [Int] = []
        sections.requestSelection = { requests.append($0) }
        XCTAssertTrue(try swipe(sections, 1, finger: -210))
        XCTAssertTrue(try swipe(sections, 8, finger: 0))
        XCTAssertTrue(requests.isEmpty)
        XCTAssertEqual(sections.selectedIndex, 0)
    }

    func testReleasedSwipeWaitsForTheRequestedPage() throws {
        let (sections, _) = sections(2, rtl: false)
        var requests: [Int] = []
        sections.requestSelection = { requests.append($0) }
        XCTAssertTrue(try swipe(sections, 1, finger: -210))
        XCTAssertTrue(try swipe(sections, 4, finger: 0))
        XCTAssertEqual(requests, [1])
        XCTAssertEqual(sections.selectedIndex, 0)
        sections.select(1, animated: false)
        XCTAssertEqual(sections.selectedIndex, 1)
        XCTAssertFalse(sections.isAttached(0))
    }

    func testRightToLeftPutsTheNextSectionOnTheLeft() {
        let (sections, pages) = sections(3, rtl: true)
        sections.select(1, animated: false)
        XCTAssertEqual(pages[1].frame.minX, 0)
        sections.select(2, animated: true)
        XCTAssertEqual(pages[1].frame.minX, 400, "the page being left slides out to the right")
        XCTAssertEqual(pages[2].frame.minX, 0)
    }

    func testRightToLeftFingerMovingRightRevealsTheNextSectionAndReleaseSwitches() throws {
        let (sections, pages) = sections(2, rtl: true)
        var positions: [CGFloat] = []
        var selections: [Int] = []
        sections.onPosition = { position, _ in positions.append(position) }
        sections.onSelect = { selections.append($0) }

        XCTAssertFalse(try swipe(sections, 1, finger: -30), "there is no section before the first one")
        XCTAssertTrue(pages[1].superview == nil)

        XCTAssertTrue(try swipe(sections, 1, finger: 30))
        XCTAssertTrue(try swipe(sections, 2, finger: 60))
        XCTAssertEqual(pages[0].frame.minX, 90)
        XCTAssertEqual(pages[1].frame.minX, -310)
        XCTAssertEqual(positions.last ?? 0, 0.225, accuracy: 0.0001)

        XCTAssertTrue(try swipe(sections, 2, finger: 120))
        XCTAssertTrue(try swipe(sections, 4, finger: 0))
        XCTAssertEqual(selections, [1])
        XCTAssertEqual(sections.selectedIndex, 1)
        XCTAssertEqual(pages[1].frame.minX, 0)
    }

    func testSwitchingTheInterfaceDirectionLiveMovesTheSectionsOver() {
        let (sections, pages) = sections(3, selected: 1, rtl: false)
        sections.select(2, animated: true)
        XCTAssertEqual(pages[1].frame.minX, -400)
        LoomMacPageView.setInterfaceRightToLeft(true)
        sections.view.layoutSubtreeIfNeeded()
        XCTAssertEqual(sections.selectedIndex, 2)
        XCTAssertEqual(pages[2].frame.minX, 0)
        XCTAssertNil(pages[2].layer?.animation(forKey: "position"))
        XCTAssertNil(pages[1].superview)
        sections.select(1, animated: false)
        XCTAssertEqual(pages[1].frame.minX, 0)
        sections.select(0, animated: true)
        XCTAssertEqual(pages[1].frame.minX, -400, "back to the first section, the page leaves to the left")
    }

    func testLeftToRightKeepsTheNextSectionOnTheRight() throws {
        let (sections, pages) = sections(2, rtl: false)
        XCTAssertTrue(try swipe(sections, 1, finger: -30))
        XCTAssertTrue(try swipe(sections, 2, finger: -60))
        XCTAssertEqual(pages[0].frame.minX, -90)
        XCTAssertEqual(pages[1].frame.minX, 310)
    }
}

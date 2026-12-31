import Foundation
import XCTest
@testable import LoomCore
@testable import LoomRenderer

extension Screen {
    func shownOffset(of element: Element) -> CGPoint {
        guard drawsRustPage, LoomLazyAnchor.isAttached(element, in: runtime) else { return element.scrollOffset }
        let place = hostedPage?.places(runtime).first { $0.element === element }?.place
        XCTAssertNotNil(place)
        return place?.offset ?? element.scrollOffset
    }
}

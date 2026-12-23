import Foundation
import LoomCore

extension Screen {
    func absoluteFrame(_ element: Element) -> CGRect {
        window(element).bounds(CGRect(origin: .zero, size: element.frame.size)).offsetBy(dx: -element.style.offsetX, dy: -element.style.offsetY)
    }

    func element(withId id: String) -> Element? {
        var found: Element?
        runtime.root.forEachDescendant { element in
            if found == nil, element.style.id == id { found = element }
        }
        return found
    }
}

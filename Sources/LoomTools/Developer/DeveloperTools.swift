import Foundation
@_spi(LoomTools) import LoomCore
@_spi(LoomTools) import LoomUI

extension LoomDeveloperSession {
    func pinShift(_ element: Element) -> CGFloat { view.automationPinShift(element) }

    func openMenu(of element: Element, at local: CGPoint?) -> Bool { view.automationMenu(element, at: local) }

    func focus(on element: Element) { view.focus(element) }

    func press(_ key: String) -> Bool { view.automationKey(key) }

    func select(_ index: Int, in element: Element) -> Bool { view.automationSelect(element, index: index) }
}

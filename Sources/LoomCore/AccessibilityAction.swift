import CLoomBridge
package struct LoomAccessibilityAction {
    package let name: String, handler: () -> Bool

    package init(name: String, handler: @escaping () -> Bool) { (self.name, self.handler) = (name, handler) }
}

public extension Element {
    func accessibilityPressAction(trust: LoomTrust) -> Int32? { trust == .app ? style.onAccessibilityPress : nil }
}

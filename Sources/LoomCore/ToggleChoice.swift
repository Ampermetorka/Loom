public struct LoomToggleChoice {
    public private(set) weak var toggle: Element?
    public let side: Bool

    public init(_ toggle: Element, side: Bool) {
        self.toggle = toggle
        self.side = side
    }

    public static func isKept(by toggle: Element, in pressed: Element) -> Bool {
        !toggle.style.controlled && !toggle.style.disabled && !pressed.style.disabled
    }
}

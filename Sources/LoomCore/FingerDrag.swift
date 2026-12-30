public enum LoomHostPointerButtons {
    public private(set) static var pressed = 0

    public static func followMouse(kind: UInt32, button: UInt32) {
        switch kind {
        case 1 where button < 3: pressed |= 1 << button
        case 2 where button < 3: pressed &= ~(1 << button)
        case 0 where button == 0, 4:
            pressed = 0
        default:
            break
        }
    }
}

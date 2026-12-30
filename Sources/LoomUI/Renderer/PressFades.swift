import Foundation
import LoomCore

public struct PressFades {
    public static var areInstant = false
}

extension Painter {
    var pressLook: Element? {
        guard let pressed, pressed !== leftPress else { return nil }
        return pressed
    }
}

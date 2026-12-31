public enum LoomCursorName: String, CaseIterable, Equatable, Sendable {
    case arrow
    case pointingHand
    case iBeam
    case iBeamVertical
    case crosshair
    case openHand
    case closedHand
    case resizeLeftRight
    case resizeUpDown
    case resizeLeft
    case resizeRight
    case resizeUp
    case resizeDown
    case resizeNorthWestSouthEast
    case resizeNorthEastSouthWest
    case operationNotAllowed
    case dragCopy
    case dragLink
    case contextualMenu
    case disappearingItem

    public init?(named name: String) {
        switch name {
        case "pointer", "hand": self = .pointingHand
        case "text", "ibeam": self = .iBeam
        case "ew", "resizeHorizontal": self = .resizeLeftRight
        case "resizeVertical": self = .resizeUpDown
        default: self.init(rawValue: name)
        }
    }
}

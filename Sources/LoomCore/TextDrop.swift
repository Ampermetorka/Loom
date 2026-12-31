import Foundation

public enum LoomTextDropAction: UInt8, Equatable {
    case none
    case copy
    case move
    case generic
}

public enum LoomTextDrop {
    public static let threshold: CGFloat = 3
}

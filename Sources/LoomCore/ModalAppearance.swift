import Foundation

public enum LoomModalAppear: Equatable {
    case bottomToCenter
    case scaleCenter
    case scaleFrom(CGRect)
    case alpha
    case none
    case animateBackground
}

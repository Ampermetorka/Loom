import Foundation
import LoomCore
@_exported import enum LoomCore.LoomModalAppear
import LoomGeometry

extension LoomModalAppear {
    var planKind: String {
        switch self {
        case .bottomToCenter: return "bottom"
        case .scaleCenter: return "scale"
        case .scaleFrom: return "rect"
        case .alpha: return "alpha"
        case .none: return "none"
        case .animateBackground: return "background"
        }
    }

    var planSource: Value {
        guard case let .scaleFrom(rect) = self else { return .null }
        return LoomDocumentModal.rectValue(rect)
    }
}

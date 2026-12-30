import CLoomHost
import Foundation
import LoomCore

enum RaisedPlane: Hashable {
    case view
    case over(ObjectIdentifier)
    case scroll(ObjectIdentifier)

    var host: ObjectIdentifier? {
        switch self {
        case .view: nil
        case let .over(host), let .scroll(host): host
        }
    }
}

struct RaisedLayer {
    struct Presented {
        let element: Element
        let origin: CGPoint
        let isForeground: Bool
        let parts: Painter.RaisedParts
        let takes: (CGPoint) -> Bool
    }

    let screen: Screen
    var plane = RaisedPlane.view
    var presented: Presented?
}

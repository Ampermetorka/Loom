import Foundation
import LoomCore

enum LoomPresentationPlan {
    enum Move: Equatable {
        case none
        case jump
        case animate(LoomCurve)
    }

    static func routes<Host: AnyObject, Route: AnyObject>(_ hosts: [(element: Element, host: Host)], previous: [ObjectIdentifier: Route],
                                                          shown: (Route) -> (element: Element?, host: Host?), make: (Element, Host) -> Route) -> (routes: [ObjectIdentifier: Route], changed: [Route]) {
        var next: [ObjectIdentifier: Route] = [:]
        for (element, host) in hosts {
            let id = ObjectIdentifier(element)
            if let current = previous[id], case let known = shown(current), known.element === element, known.host === host {
                next[id] = current
            } else {
                next[id] = make(element, host)
            }
        }
        func differs(_ route: Route, from other: [ObjectIdentifier: Route]) -> Bool {
            guard let element = shown(route).element else { return false }
            return other[ObjectIdentifier(element)] !== route
        }
        return (next, previous.values.filter { differs($0, from: next) } + next.values.filter { differs($0, from: previous) })
    }

    static func move(from frame: CGRect, to target: CGRect, animation: Double, curve: LoomCurve?) -> Move {
        guard frame != target else { return .none }
        guard animation > 0 else { return .jump }
        return .animate(curve ?? LoomCurve(kind: .timing("easeOut"), duration: animation, delay: 0))
    }
}

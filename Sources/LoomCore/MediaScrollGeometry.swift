import Foundation

package enum LoomMediaScrollPolicy {
    package static func container<Layer>(for element: Element, mediaFollowsScroll: Bool, hostedViewsFollowScroll: Bool,
                                 layer: (Element) -> (value: Layer, horizontal: Bool, attached: Bool)?) -> (Element, Layer)? {
        guard hostedViewsFollowScroll || (mediaFollowsScroll && element.kind == .media) else { return nil }
        var parent = element.parent
        while let scroll = parent {
            if scroll.kind == .scroll {
                guard let candidate = layer(scroll), !candidate.horizontal, candidate.attached else { return nil }
                return (scroll, candidate.value)
            }
            parent = scroll.parent
        }
        return nil
    }
}

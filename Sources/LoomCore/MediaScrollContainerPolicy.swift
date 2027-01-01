import Foundation

package enum LoomMediaScrollContainerPolicy {
    package static func allowsRaisedHost(isVerticalScroll: Bool, attached: Bool, mediaFollowsScroll: Bool, hostedViewsFollowScroll: Bool) -> Bool {
        isVerticalScroll && attached && (mediaFollowsScroll || hostedViewsFollowScroll)
    }
}

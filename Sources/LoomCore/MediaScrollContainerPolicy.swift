import Foundation

package enum LoomMediaScrollContainerPolicy {
    package static func follow(contentOrigin: CGPoint, contentSize: CGSize, currentFrame: CGRect) -> CGRect? {
        let frame = CGRect(origin: contentOrigin, size: contentSize)
        return frame == currentFrame ? nil : frame
    }

    package static func allowsRaisedHost(isVerticalScroll: Bool, attached: Bool, mediaFollowsScroll: Bool, hostedViewsFollowScroll: Bool) -> Bool {
        isVerticalScroll && attached && (mediaFollowsScroll || hostedViewsFollowScroll)
    }
}

import Foundation
import LoomCore

extension LoomDocumentModal {
    struct Relayout: Equatable {
        let frame: CGRect
        let duration: Double?
        let retargetsMorph: Bool

        init?(from before: CGSize, to page: CGSize, contentSize: @autoclosure () -> CGSize, resizing: Bool, duration: Double?, morphOpening: Bool) {
            guard shouldRelayoutContent(before: before, page: page, contentSize: contentSize(), resizing: resizing) else { return nil }
            frame = CGRect(origin: .zero, size: page)
            self.duration = duration
            retargetsMorph = morphOpening
        }
    }
}

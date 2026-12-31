import Foundation

struct InlineEmoji {
    typealias Item = (rect: CGRect, id: String, spoiler: Bool)

    struct Picture: Equatable {
        let id: UInt32
        let frame: CGRect
    }
}

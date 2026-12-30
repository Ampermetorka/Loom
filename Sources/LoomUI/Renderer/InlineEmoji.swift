import Foundation
import LoomCore

struct InlineEmoji {
    typealias Item = (rect: CGRect, id: String, spoiler: Bool)

    struct Picture: Equatable {
        let id: UInt32
        let frame: CGRect
    }
}

extension Typesetter.Placed {
    func forEachImage(_ marks: [Mark], concealed: Bool = false, draw: (String, CGRect, Mark) -> Void) {
        block.forEachImageRect(marks, concealed: concealed, origin: { CGPoint(x: block.lead($0, width: width, align: align), y: 0) }, draw: draw)
    }
}

extension Painter {
    func emoji(_ items: [InlineEmoji.Item], of e: Element, at origin: CGPoint, tint: Ink?) -> [InlineEmoji.Picture?] {
        items.isEmpty ? [] : mountEmoji?(items, e, origin, tint ?? state(of: e)?.tint) ?? []
    }
}

import CLoomBridge
import Foundation

struct LoomParagraphBlocks {
    let items: [LoomLayoutBlock]

    init(_ blocks: [LoomParagraphBlock]) {
        items = blocks.map {
            LoomLayoutBlock(start: $0.range.location, length: $0.range.length, id: $0.id,
                            padding: $0.padding, trailing: $0.trailingInset, header: $0.headerSize.height,
                            headerWidth: $0.headerSize.width, measured: true)
        }
    }
}

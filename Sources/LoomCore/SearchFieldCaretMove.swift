import CLoomBridge
import Foundation

public struct LoomSearchFieldCaretMove: Equatable {
    public let selection: NSRange
    public let anchor: Int?
    public let head: Int

    package static func step(of command: String) -> (right: Bool, extending: Bool)? {
        let bytes = Array(command.utf8.prefix(32)), action = loom_search_step(bytes, bytes.count)
        return action == 0 ? nil : (action == 2 || action == 4, action >= 3)
    }

    public init(from selection: NSRange, anchor: Int?, forward: Bool, extending: Bool, neighbor: (Int) -> Int?) {
        func move(_ next: Int) -> LoomSearchMove {
            loom_search_move(selection.location, selection.length, anchor ?? -1, forward, extending, next)
        }
        var result = move(-1)
        if result.moving >= 0, let next = neighbor(result.moving) { result = move(next) }
        self.selection = NSRange(location: result.location, length: result.length)
        self.anchor = result.anchor < 0 ? nil : result.anchor
        head = result.head
    }
}

#if LOOM_CAPTURE
import CLoomHost
import Foundation
import LoomCore
import LoomRenderer

extension Screen {
    func scrollFixture(_ list: Element, by distance: CGFloat) -> CGPoint {
        let horizontal = list.kind == .hscroll
        let previous = horizontal ? list.scrollOffset.x : list.scrollOffset.y
        let upper = horizontal ? max(0, list.contentSize.width - list.frame.width) : list.maxScrollOffset
        let next = max(0, min(upper, previous + distance))
        apply(next, to: list)
        return horizontal ? CGPoint(x: next - previous, y: 0) : CGPoint(x: 0, y: next - previous)
    }
}

enum ScreenCheck {
    private static var body: (() -> Bool)?

    static func host(scale: Double, picture: URL? = nil, size: CGSize = CGSize(width: 16, height: 16), frame: @convention(c) (Float, Float, Float, Double) -> Void = { _, _, _, _ in }, _ turn: () throws -> Bool) throws {
        let image = picture ?? FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".png")
        defer { if picture == nil { try? FileManager.default.removeItem(at: image) } }
        var failure: Error?
        let captured = withoutActuallyEscaping(turn) { turn in
            body = {
                do { return try turn() } catch {
                    failure = error
                    return false
                }
            }
            defer { body = nil }
            return loom_host_capture(image.path, Float(size.width), Float(size.height), Float(scale), frame, { _, _, _, _, _, _ in },
                                         { _, _, _, _, _, _ in }, { _, _, _ in }, { _ in ScreenCheck.body?() ?? false })
        }
        if let failure { throw failure }
        guard captured else { throw Failure("could not start the headless host") }
    }
}
#endif

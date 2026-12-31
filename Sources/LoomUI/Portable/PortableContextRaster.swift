#if LOOM_PORTABLE
import Foundation
import LoomApp; import LoomCore
import LoomGeometry

public protocol LoomContextPictureBackend: LoomPictureBackend {
    func image(of text: LoomHostTextLayout, in frame: CGRect, scale: CGFloat) -> LoomPixelImage?
    func image(of ink: LoomInkScene, region: CGRect, scale: CGFloat) -> LoomPixelImage?
}

final class LoomContextTexts {
    private struct Key: Hashable {
        let label: LoomCoreTextBackend.Label
        let width: CGFloat
        let scale: CGFloat
    }

    typealias Picture = (image: LoomPixelImage, frame: CGRect)

    private static let margin: CGFloat = 2
    private static let kept = 512

    private var pictures: [Key: Picture] = [:]

    func picture(of label: LoomCoreTextBackend.Label, width: CGFloat, scale: CGFloat) -> Picture? {
        guard label.length > 0 else { return nil }
        let key = Key(label: label, width: width, scale: scale)
        if let known = pictures[key] { return known }
        guard let picture = label.layout(width: width).flatMap({ Self.picture(of: $0, scale: scale) }) else { return nil }
        if pictures.count >= Self.kept { pictures = [:] }
        pictures[key] = picture
        return picture
    }

    static func settled(_ point: CGPoint, scale: CGFloat) -> CGPoint {
        CGPoint(x: ((point.x - margin) * scale).rounded() / scale + margin, y: ((point.y - margin) * scale).rounded() / scale + margin)
    }

    static func picture(of layout: LoomHostTextLayout, scale: CGFloat, within area: CGRect = .infinite) -> Picture? {
        guard let backend = LoomPictureBackends.current as? LoomContextPictureBackend, layout.size.width > 0 else { return nil }
        let margin = Self.margin
        let columns = ((layout.size.width + margin * 2) * scale).rounded(.up)
        let rows = ((layout.size.height + margin * 2) * scale).rounded(.up)
        let left = max(0, ((area.minX + margin) * scale).rounded(.down) - 1), right = min(columns, ((area.maxX + margin) * scale).rounded(.up) + 1)
        let top = max(0, ((area.minY + margin) * scale).rounded(.down) - 1), bottom = min(rows, ((area.maxY + margin) * scale).rounded(.up) + 1)
        guard left < right, top < bottom else { return nil }
        let frame = CGRect(x: left / scale - margin, y: top / scale - margin, width: (right - left) / scale, height: (bottom - top) / scale)
        return backend.image(of: layout, in: frame, scale: scale).map { ($0, frame) }
    }
}
#endif

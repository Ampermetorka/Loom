import Foundation

public enum LoomModalMorphGeometry {
    public static let blankSampleSide = 8
    public static let blankAlphaThreshold: UInt8 = 8

    public static func cgScreenRect(nsRect: CGRect, primaryScreenHeight: CGFloat?) -> CGRect {
        CGRect(x: nsRect.minX, y: (primaryScreenHeight ?? nsRect.maxY) - nsRect.maxY, width: nsRect.width, height: nsRect.height)
    }

    public static func snapshotPixelSize(boundsSize: CGSize, scale: CGFloat) -> (width: Int, height: Int)? {
        let w = (boundsSize.width * scale).rounded(), h = (boundsSize.height * scale).rounded()
        return w > 0 && h > 0 && w < CGFloat(Int.max) && h < CGFloat(Int.max) ? (Int(w), Int(h)) : nil
    }

    public static func isMostlyBlank(pixels: Data, width: Int = blankSampleSide, height: Int = blankSampleSide, bytesPerRow: Int, alphaThreshold: UInt8 = blankAlphaThreshold) -> Bool {
        guard width > 0, height > 0, width <= Int.max / 4, bytesPerRow >= width * 4, pixels.count >= width * 4, height - 1 <= (pixels.count - width * 4) / bytesPerRow else { return false }
        return (0..<height).allSatisfy { y in stride(from: 3, to: width * 4, by: 4).allSatisfy { pixels[pixels.startIndex + y * bytesPerRow + $0] < alphaThreshold } }
    }

    public static func largestCornerRadius<Layer>(in layer: Layer, smallestSide: CGFloat, cornerRadius: (Layer) -> CGFloat, boundsSize: (Layer) -> CGSize, sublayers: (Layer) -> [Layer]) -> CGFloat {
        var radius = cornerRadius(layer)
        for sub in sublayers(layer) where min(boundsSize(sub).width, boundsSize(sub).height) >= smallestSide {
            radius = max(radius, largestCornerRadius(in: sub, smallestSide: smallestSide, cornerRadius: cornerRadius, boundsSize: boundsSize, sublayers: sublayers))
        }
        return radius
    }

    public static func controlShape<Node, Corners>(
        root: Node, allCorners: Corners, coverageRatio: CGFloat = 0.7, boundsSize: (Node) -> CGSize,
        overrideRadius: (Node) -> CGFloat?, providedShape: (Node) -> (radius: CGFloat, corners: Corners)?,
        layerCornerRadius: (Node) -> CGFloat, children: (Node) -> [Node]
    ) -> (radius: CGFloat, corners: Corners) {
        let rootSize = boundsSize(root), circle = min(rootSize.width, rootSize.height) / 2
        guard circle > 0 else { return (0, allCorners) }
        let threshold = min(rootSize.width, rootSize.height) * coverageRatio
        func scan(_ node: Node) -> (CGFloat, Corners) {
            if let radius = overrideRadius(node) {
                let nodeSize = boundsSize(node)
                return (max(0, min(radius, min(nodeSize.width, nodeSize.height) / 2)), allCorners)
            }
            if let provided = providedShape(node) { return (provided.radius, provided.corners) }
            var radius = layerCornerRadius(node), corners = allCorners
            for sub in children(node) where min(boundsSize(sub).width, boundsSize(sub).height) >= threshold {
                let hit = scan(sub)
                if hit.0 > radius { (radius, corners) = hit }
            }
            return (radius, corners)
        }
        let hit = scan(root)
        return (min(circle, hit.0), hit.1)
    }
}

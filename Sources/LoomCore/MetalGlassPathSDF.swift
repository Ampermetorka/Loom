import CLoomBridge
import Foundation

extension LoomGlassFieldRect {
    init(_ box: [Double]) {
        self.init(x: box[0], y: box[1], width: box[2], height: box[3])
    }

    package init(_ r: CGRect) {
        self.init(x: Double(r.origin.x), y: Double(r.origin.y), width: Double(r.size.width), height: Double(r.size.height))
    }

    var box: [Double] { [x, y, width, height] }
}

public enum MetalGlassPathSDF {
    public static let threshold: Float = 0.5

    public static func imageRect(box: [Double], dark: Bool = false) -> [Double] {
        loom_glass_image_rect(LoomGlassFieldRect(box), dark).box
    }

    public static func groupImageRect(box: [Double], m: Double, spacing: Double, dark: Bool = false) -> [Double] {
        loom_glass_group_image_rect(LoomGlassFieldRect(box), m, spacing, dark).box
    }

    public enum Step: Equatable {
        case move([Double])
        case line([Double])
        case quad([Double], [Double])
        case cubic([Double], [Double], [Double])
        case close
    }

    public static let coordinateLimit = 1e6
    public static let elementLimit = 1 << 15
    public static let cachedFields = 16
    public static let cachedFieldPixels = 1 << 24

    static func words(_ steps: [Step]) -> [UInt64] {
        var data = GlassProgramWords()
        data.path(steps)
        return data.words
    }

    public static func fillable(_ steps: [Step], scale: Double) -> Bool {
        let data = words(steps)
        return loom_glass_fillable(data, data.count, scale)
    }

    public static func usable(_ values: [Double]) -> Bool { values.allSatisfy { abs($0) <= coordinateLimit } }

    public static func pixelSize(width: Double, height: Double, scale: Double) -> (width: Int, height: Int)? {
        let size = loom_glass_field_plan(width, height, scale, 0, false)
        return size.width > 0 ? (size.width, size.height) : nil
    }
}

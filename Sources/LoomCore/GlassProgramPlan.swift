import CLoomBridge
import Foundation

public struct MetalGlassPlan {
    public var root: MetalGlassScene
    public var scene: MetalGlassScene
    public var pyramid: MetalGlassPyramidPlan
    public var geometry: MetalGlassCapture
    public var canvas: [Double]
    public var originPixels: [Int]
    public var rootPixels: [Int]
    public var width: Int
    public var height: Int

    public init(root: MetalGlassScene, scene: MetalGlassScene, pyramid: MetalGlassPyramidPlan, geometry: MetalGlassCapture, canvas: [Double],
                originPixels: [Int], rootPixels: [Int], width: Int, height: Int) {
        self.root = root
        self.scene = scene
        self.pyramid = pyramid
        self.geometry = geometry
        self.canvas = canvas
        self.originPixels = originPixels
        self.rootPixels = rootPixels
        self.width = width
        self.height = height
    }

    public init?(scene: MetalGlassScene, pad: Double) {
        let elements = scene.elements
        let frames = elements.count == 1 && elements[0].frame.count == 4 ? elements[0].frame : elements.flatMap { $0.frame.prefix(4) }
        let opts = scene.renderOptions, n = scene.inputs.numbers
        let shape = scene.shapeTransform.flatMap { v in
            v.count == 4 ? LoomGlassFrame(x: v[0], y: v[1], width: v[2], height: v[3]) : nil
        }
        let request = LoomGlassPlanRequest(shape: shape ?? LoomGlassFrame(), canvas: LoomGlassPair(x: scene.canvas[0], y: scene.canvas[1]),
            scale: scene.scale, backdrop: scene.backdropScale, margin: scene.marginWidth, pad: pad, apron: opts.pyramidApronK,
            reach: opts.pyramidReach, outset: opts.pyramidExtraOutset, noBase: opts.pyramidNoBaseMip, yUp: opts.pyramidYUp,
            stretch: opts.pyramidCoversStretch)
        let format = opts.pyramidCaptureFormat
        let made = loom_glass_plan(request, frames, frames.count, n.values, n.values.count, n.low, n.high, format, format.utf8.count)
        guard made.size.x > 0 else { return nil }
        let box = [made.canvas.x, made.canvas.y, made.canvas.width, made.canvas.height]
        self.init(root: scene, scene: scene.offset(by: box[0], box[1], canvas: [box[2], box[3]]),
                  pyramid: MetalGlassPyramidPlan(made.pyramid), geometry: MetalGlassCapture(made.geometry), canvas: box,
                  originPixels: made.originPixels.pair, rootPixels: made.rootPixels.pair, width: made.size.x, height: made.size.y)
    }

    public func rootRect(_ r: [Double]) -> [Double] { [r[0] + canvas[0], r[1] + canvas[1], r[2], r[3]] }

    public func contentRect(glass f: [Double]) -> [Double] {
        let k = root.scale
        let px = [(f[0] - canvas[0]) * k, (f[1] - canvas[1]) * k, f[2] * k, f[3] * k]
        let o = MetalGlassForeground.contentOffscreen(glassPixels: px)
        return [Double(o[0]) / k, Double(o[1]) / k, Double(o[2]) / k, Double(o[3]) / k]
    }
}

public struct MetalGlassGroupLayout {
    public var clamp: Double
    public var rects: [[Double]]
    public var rect: [Double]

    public init(boxes: [[Double]], spacing: Double, dark: Bool) {
        let input = boxes.map { LoomGlassFieldRect($0) }
        var output = [LoomGlassFieldRect](repeating: LoomGlassFieldRect(), count: boxes.count)
        let group = loom_glass_field_layout(input, input.count, spacing, dark, &output, output.count)
        clamp = group.clamp
        rect = group.rect.box
        rects = output.map(\.box)
    }
}

extension MetalGlassScene {
    public mutating func tuneGroup(innerMinimum m: Double) {
        guard inputs.numbers[.innerRefractionAmount] != nil else { return }
        inputs.numbers[.innerRefractionAmount] = -min(60, m / 2)
        inputs.numbers[.innerRefractionHeight] = min(20, m / 4)
    }
}

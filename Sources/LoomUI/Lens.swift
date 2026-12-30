import Foundation
import LoomCore
import LoomCoreAnimationCA
import LoomGeometry
import LoomNavigation

final class LoomLensRuntime {
    static let shared = LoomLensRuntime()

    static var portalType: CALayer.Type? {
        guard #available(macOS 26.0, *), LoomGlassTemplates.available else { return nil }
        return validatedPortalType
    }

    private static let validatedPortalType: CALayer.Type? = {
        guard let type = NSClassFromString("CAPortalLayer") as? CALayer.Type,
              supports(type, setters: ["sourceLayer": "@", "hidesSourceLayer": "B", "matchesPosition": "B", "matchesTransform": "B"]) else { return nil }
        return type
    }()

    private let layerTypes: [String: CALayer.Type]
    private let effectTypes: [String: NSObject.Type]
    private let filterClass: NSObjectProtocol
    private let filterSelector = NSSelectorFromString("filterWithName:")

    private init?() {
        guard let portalType = Self.portalType else { return nil }
        var layerTypes: [String: CALayer.Type] = ["CAPortalLayer": portalType]
        var effectTypes: [String: NSObject.Type] = [:]
        for name in ["CABackdropLayer", "CASDFLayer", "CASDFElementLayer"] {
            guard let type = NSClassFromString(name) as? CALayer.Type else { return nil }
            layerTypes[name] = type
        }
        for name in ["CASDFOutputEffect", "CASDFGlassDisplacementEffect", "CASDFKeyFillHighlightEffect"] {
            guard let type = NSClassFromString(name) as? NSObject.Type else { return nil }
            effectTypes[name] = type
        }
        guard let filterType = NSClassFromString("CAFilter"),
              let filterClass = filterType as AnyObject as? NSObjectProtocol,
              let factory = class_getClassMethod(filterType, filterSelector),
              Self.matches(factory, result: "@", arguments: ["@"]),
              Self.supports(filterType, setters: ["name": "@"]),
              Self.supports(layerTypes["CABackdropLayer"]!, setters: ["scale": "d"]),
              Self.supports(layerTypes["CASDFLayer"]!, setters: ["effect": "@", "smoothness": "d"]),
              Self.supports(layerTypes["CASDFElementLayer"]!, setters: ["mode": "@", "operation": "@"]),
              Self.supports(effectTypes["CASDFOutputEffect"]!, setters: ["minimum": "d", "maximum": "d"]),
              Self.supports(effectTypes["CASDFGlassDisplacementEffect"]!, setters: ["height": "d", "curvature": "d", "angle": "d", "maskOffset": "d"]),
              Self.supports(effectTypes["CASDFKeyFillHighlightEffect"]!, setters: [
                "keyColor": "^{CGColor", "fillColor": "^{CGColor", "keyHeight": "d", "fillHeight": "d",
                "keyAngle": "d", "fillAngle": "d", "keySpread": "d", "fillSpread": "d",
                "keyAmount": "d", "fillAmount": "d", "curvature": "d",
              ]) else {
            return nil
        }
        self.layerTypes = layerTypes
        self.effectTypes = effectTypes
        self.filterClass = filterClass
        guard makeFilter("glassBackground", inputs: LoomGlassLensFilterConfiguration.requiredBackgroundInputs) != nil,
              makeFilter("glassForeground", inputs: LoomGlassLensFilterConfiguration.foregroundInputs) != nil,
              makeFilter("gaussianBlur", inputs: ["inputRadius", "inputNormalizeEdges"]) != nil,
              makeFilter("colorMatrix", inputs: ["inputColorMatrix", "inputPremultipliedValues"]) != nil,
              makeFilter("vibrantColorMatrix", inputs: ["inputColorMatrix", "inputClamp"]) != nil,
              makeFilter("displacementMap", inputs: ["inputAmount", "inputSourceSublayerName"]) != nil else {
            return nil
        }
    }

    static func hasSetter(_ object: NSObject, key: String) -> Bool {
        object.responds(to: NSSelectorFromString(LoomLensLayoutPlan.setterSelectorName(for: key)))
    }

    private static func supports(_ type: AnyClass, setters: [String: String]) -> Bool {
        for (key, argument) in setters {
            let selector = NSSelectorFromString(LoomLensLayoutPlan.setterSelectorName(for: key))
            guard let method = class_getInstanceMethod(type, selector), matches(method, result: "v", arguments: [argument]) else { return false }
        }
        return true
    }

    private static func matches(_ method: Method, result: String, arguments: [String]) -> Bool {
        guard method_getNumberOfArguments(method) == arguments.count + 2 else { return false }
        let returnType = method_copyReturnType(method)
        defer { free(returnType) }
        guard String(cString: returnType).hasPrefix(result) else { return false }
        for (index, expected) in arguments.enumerated() {
            guard let argument = method_copyArgumentType(method, UInt32(index + 2)) else { return false }
            let actual = String(cString: argument)
            free(argument)
            guard actual.hasPrefix(expected) else { return false }
        }
        return true
    }

    func layer(_ name: String) -> CALayer {
        let layer = layerTypes[name]!.init()
        layer.anchorPoint = .zero
        layer.masksToBounds = false
        return layer
    }

    func effect(_ name: String) -> NSObject {
        effectTypes[name]!.init()
    }

    func makeFilter(_ name: String, inputs: Set<String>) -> NSObject? {
        guard let filter = filterClass.perform(filterSelector, with: name)?.takeUnretainedValue() as? NSObject,
              filter.responds(to: NSSelectorFromString("inputKeys")),
              let keys = filter.value(forKey: "inputKeys") as? [String], inputs.isSubset(of: Set(keys)) else {
            return nil
        }
        return filter
    }

}

typealias LoomLensAnimation = LoomGlassLensAnimation

public enum LoomControlLens {
    public static var enabled: () -> Bool = { !LoomView.input.reducesTransparency }
}

final class LoomLensSurface {
    fileprivate let layers: LoomGlassLensLayerStack
    var backdrop: CALayer { layers.backdrop }
    var surface: CALayer { layers.surface }
    var unlensedContent: CALayer { layers.unlensedContent }

    private static func highlightMatrixValue() -> NSValue {
        let matrix = LoomLensLayoutPlan.highlightMatrix
        return NSValue(bytes: matrix, objCType: "{CAColorMatrix=ffffffffffffffffffff}")
    }

    init?(runtime: LoomLensRuntime) {
        guard let layers = LoomGlassLensLayerStack(
            makeLayer: runtime.layer,
            makeEffect: runtime.effect,
            makeFilter: runtime.makeFilter,
            hasSetter: LoomLensRuntime.hasSetter,
            highlightMatrix: Self.highlightMatrixValue,
            white: CGColor(red: 1, green: 1, blue: 1, alpha: 1),
            clear: CGColor(red: 0, green: 0, blue: 0, alpha: 0),
            black: CGColor(red: 0, green: 0, blue: 0, alpha: 1)
        ) else { return nil }
        self.layers = layers
    }

    func remove() {
        backdrop.removeFromSuperlayer()
        unlensedContent.removeFromSuperlayer()
        surface.removeFromSuperlayer()
    }
}

final class LoomLensLayers {
    let root = LoomLensLayers.plain()
    let content = LoomLensLayers.plain()
    private let backdropHost = LoomLensLayers.plain()
    private let contentClip = LoomLensLayers.plain()
    private let unlensed = LoomLensLayers.plain()
    private let surfaceHost = LoomLensLayers.plain()
    private let contentMask = CAShapeLayer()
    private let runtime: LoomLensRuntime?
    private var stage = LoomLensStage()
    private(set) var metal: LoomMetalLens?
    private(set) var surface: LoomLensSurface?

    static func plain() -> CALayer {
        let l = CALayer()
        l.anchorPoint = .zero
        l.masksToBounds = false
        l.delegate = LoomActionlessDelegate.shared
        return l
    }

    static var available: Bool { LoomMetalGlass.usable || LoomLensRuntime.shared != nil }

    static func make(in host: CALayer? = nil) -> LoomLensLayers? {
        let lens = LoomMetalGlass.usable ? LoomLensLayers(runtime: nil) : LoomLensRuntime.shared.map { LoomLensLayers(runtime: $0) }
        if let lens, let host {
            host.addSublayer(lens.root)
            lens.layoutHost(host.bounds)
        }
        return lens
    }

    static func unmount(_ lens: inout LoomLensLayers?) {
        lens?.reset()
        lens?.root.removeFromSuperlayer()
        lens = nil
    }

    init(runtime: LoomLensRuntime?) {
        self.runtime = runtime
        for l in [backdropHost, contentClip, unlensed, surfaceHost] { root.addSublayer(l) }
        contentClip.addSublayer(content)
        contentMask.anchorPoint = .zero
        contentMask.fillRule = .evenOdd
        contentMask.fillColor = CGColor(red: 0, green: 0, blue: 0, alpha: 1)
    }

    deinit {
        surface?.remove()
        metal?.remove()
    }

    var hasSurface: Bool { LoomLensLayoutPlan.hasSurface(hasSurfaceObject: surface != nil, hasMetal: metal != nil, progress: stage.state?.progress ?? 0) }
    var currentFrame: CGRect? { stage.state?.frame }
    var currentProgress: CGFloat? { stage.state?.progress }

    func layoutHost(_ bounds: CGRect) {
        LoomLayerTransaction.begin(animated: false)
        root.frame = bounds
        content.frame = bounds
        contentClip.frame = bounds
        LoomLayerTransaction.commit()
    }

    func update(_ plan: LoomLensPlan?) {
        let bounds = root.bounds
        guard var next = plan else {
            reset()
            return
        }
        next.canvas = bounds.size
        guard let change = stage.advance(to: next) else { return }
        guard let runtime else {
            LoomLayerTransaction.begin(animated: false)
            for l in [contentClip, unlensed, content] { l.frame = bounds }
            let lens = metal ?? LoomMetalLens(in: surfaceHost)
            if metal == nil {
                metal = lens
                surfaceHost.frame = bounds
                lens.update(frame: change.openingFrame, progress: change.openingProgress, scale: next.scale, animation: .immediate)
            }
            lens.update(frame: next.frame, progress: next.progress, scale: next.scale, animation: .immediate)
            LoomLayerTransaction.commit()
            return
        }
        LoomLayerTransaction.begin(animated: false)
        for l in [contentClip, unlensed] { l.frame = bounds }
        for l in [backdropHost, surfaceHost] {
            l.frame = next.renderBounds
            l.bounds = next.renderBounds
        }
        content.frame = bounds
        contentMask.frame = bounds
        contentMask.contentsScale = next.scale
        if next.showsSurface, surface == nil, let surface = LoomLensSurface(runtime: runtime) {
            self.surface = surface
            backdropHost.addSublayer(surface.backdrop)
            unlensed.addSublayer(surface.unlensedContent)
            surfaceHost.addSublayer(surface.surface)
            surface.layers.update(frame: change.openingFrame, progress: 0, canvasSize: next.canvas, scale: next.scale, animation: .immediate)
            contentMask.path = maskPath(change.previous ?? next)
            surface.unlensedContent.mask = contentMask
        }
        if let surface {
            surface.layers.update(frame: next.frame, progress: next.progress, canvasSize: next.canvas, scale: next.scale, animation: .immediate)
            LoomLensAnimation.immediate.update(contentMask, key: "path", value: maskPath(next))
        }
        LoomLayerTransaction.commit()
        if next.closes { removeSurface() }
    }

    private func maskPath(_ plan: LoomLensPlan) -> CGPath {
        let path = CGMutablePath()
        path.addRect(plan.maskBounds)
        path.addRoundedRect(in: plan.frame, cornerWidth: plan.cornerRadius, cornerHeight: plan.cornerRadius)
        return path
    }

    func reset() {
        stage.reset()
        removeSurface()
        metal?.remove()
        metal = nil
    }

    private func removeSurface() {
        LoomLayerTransaction.begin(animated: false)
        contentMask.removeAllAnimations()
        surface?.remove()
        surface = nil
        LoomLayerTransaction.commit()
    }
}

import CLoomBridge
import LoomBridge
import LoomCore
import LoomCoreAnimation
import LoomCoreAnimationCA
import LoomGeometry

public final class LoomModalTransition {
    public static let allCorners: CACornerMask = [.layerMinXMinYCorner, .layerMaxXMinYCorner, .layerMinXMaxYCorner, .layerMaxXMaxYCorner]

    static var shadowRadius: CGFloat { NavigationLayout.shadowRadius }

    struct Skin {
        let contents: CGImage?
        let controlImage: CGImage?
        let backgroundColor: CGColor?
        let borderWidth: CGFloat
        let borderColor: CGColor?
        let cornerRadius: CGFloat
        let controlCornerRadius: CGFloat
        let controlCorners: CACornerMask

        var style: ModalMorphStyle {
            ModalMorphStyle(cornerRadius: cornerRadius, controlCornerRadius: controlCornerRadius, controlCorners: controlCorners.rawValue,
                            borderWidth: borderWidth, backgroundAlpha: backgroundColor?.alpha, hasControl: controlImage != nil)
        }
    }

    private let views: ModalMorphViews
    private let maskLayer = CAShapeLayer()
    private let controlLayer = CALayer()
    private let control: CGRect
    private let style: ModalMorphStyle
    private let landingLayer: CALayer?
    private let backgroundColor: CGColor?
    private let settings: Settings
    private let completion: () -> Void
    private let player: LoomBridgeObject
    public private(set) var isOpening: Bool

    public var presentedOpeningFrame: CGRect? {
        guard isOpening else { return nil }
        return views.bubble.presentation()?.frame ?? control
    }

    init(_ views: ModalMorphViews, player: LoomBridgeObject, skin: Skin, control: CGRect, opening: Bool, landingLayer: CALayer?, settings: Settings, completion: @escaping () -> Void) {
        self.views = views
        self.player = player
        self.control = control
        self.landingLayer = landingLayer
        self.settings = settings
        self.completion = completion
        style = skin.style
        backgroundColor = skin.backgroundColor
        isOpening = opening

        let bubble = views.bubble
        bubble.backgroundColor = skin.backgroundColor
        bubble.borderWidth = skin.borderWidth
        bubble.borderColor = skin.borderColor
        bubble.contents = skin.contents
        bubble.contentsGravity = .resizeAspectFill
        bubble.contentsScale = views.scale
        for layer in [bubble, controlLayer] {
            layer.masksToBounds = true
            if #available(macOS 10.15, *) { layer.cornerCurve = .continuous }
        }
        maskLayer.anchorPoint = .zero
        maskLayer.contentsScale = views.scale
        settings.configureMask(maskLayer)
        views.shadow.shadowRadius = Self.shadowRadius
        views.shadow.shadowOffset = .zero
        controlLayer.contents = skin.controlImage
        controlLayer.contentsScale = views.scale
        controlLayer.cornerRadius = skin.controlCornerRadius
        controlLayer.maskedCorners = skin.controlCorners
        controlLayer.zPosition = 1
    }

    func start() {
        let reveal = views.attach(controlLayer, prepare: landingLayer == nil ? settings.prepareViews : nil)
        views.holdContent()
        play()
        reveal()
        views.hideModal()
    }

    public func retarget(to modal: CGRect, contentSize: CGSize) {
        let size = views.contentSize == nil ? modal.size : contentSize
        let next = player.use { loom_modal_redirect($0, .init(modal), .init(width: size.width, height: size.height), playedTime, style.shadow) }
        guard next.valid else { return }
        views.resize(to: modal, contentSize: CGSize(width: next.content.width, height: next.content.height))
        play()
    }

    private var playedTime: Double {
        guard let move = views.bubble.animation(forKey: "modalMorph.position"), move.beginTime > 0 else { return 0 }
        return views.bubble.convertTime(CACurrentMediaTime(), from: nil) - move.beginTime
    }

    private func track() -> (LoomModalTrack, [ModalMorphFrame]) {
        let scale = settings.durationScale()
        var frames = Array(repeating: ModalMorphFrame(), count: 128)
        func read(_ capacity: Int) -> LoomModalTrack { player.use { loom_modal_track($0, scale, &frames, capacity) } }
        var track = read(frames.count)
        if track.count > frames.count {
            frames = Array(repeating: ModalMorphFrame(), count: track.count)
            track = read(track.count)
        }
        return (track, Array(frames.prefix(track.count)))
    }

    private func play() {
        let (track, frames) = track()
        guard !frames.isEmpty else { return }
        let bubble = views.bubble, shadow = views.shadow, anchor = bubble.anchorPoint
        let keyTimes = frames.map { NSNumber(value: $0.fraction) }
        func keyframes(_ keyPath: String, _ values: [Any]) -> CAKeyframeAnimation {
            let animation = CAKeyframeAnimation(keyPath, values: values, times: keyTimes, seconds: track.duration)
            animation.isRemovedOnCompletion = false
            animation.fillMode = .forwards
            return animation
        }
        func points(_ value: (ModalMorphFrame) -> CGPoint) -> [Any] { frames.map { NSValue(point: value($0)) } }
        func rects(_ value: (ModalMorphFrame) -> CGRect) -> [Any] { frames.map { NSValue(rect: value($0)) } }
        func numbers(_ value: (ModalMorphFrame) -> Double) -> [Any] { frames.map { NSNumber(value: value($0)) } }

        let perCorner = style.corners != UInt8(Self.allCorners.rawValue)
        let positions = points { $0.position(anchor: anchor) }, bounds = rects { $0.bounds }
        let paths = frames.map { frame in
            perCorner ? Self.cornerPath(frame.bounds, frame.radii)
                : CGPath(roundedRect: frame.bounds, cornerWidth: frame.radius, cornerHeight: frame.radius, transform: nil)
        }
        var tracks: [(layer: CALayer, path: String, key: String, values: [Any])] = [
            (bubble, "position", "modalMorph.position", positions), (bubble, "bounds", "modalMorph.bounds", bounds), (bubble, "borderWidth", "modalMorph.borderWidth", numbers { $0.borderWidth }),
            (shadow, "position", "modalMorph.position", positions), (shadow, "bounds", "modalMorph.bounds", bounds), (shadow, "shadowPath", "modalMorph.shadowPath", paths), (shadow, "shadowOpacity", "modalMorph.shadowOpacity", numbers { $0.shadowOpacity }),
        ]
        tracks += perCorner ? [(maskLayer, "path", "modalMorph.maskPath", paths), (maskLayer, "bounds", "modalMorph.bounds", bounds)] : [(bubble, "cornerRadius", "modalMorph.cornerRadius", numbers { $0.radius })]
        if let backgroundColor { tracks.append((bubble, "backgroundColor", "modalMorph.backgroundColor", frames.map { Self.faded(backgroundColor, $0.backgroundOpacity) })) }
        if let contentLayer = views.contentLayer {
            tracks += [
                (contentLayer, "position", "modalMorph.position", points { $0.contentPosition }), (contentLayer, "opacity", "modalMorph.opacity", numbers { $0.contentOpacity }),
                (contentLayer, "transform", "modalMorph.transform", frames.map { NSValue(caTransform3D: CATransform3DMakeScale($0.contentScale, $0.contentScale, 1)) }),
            ]
        }
        if style.hasControl {
            tracks += [
                (controlLayer, "position", "modalMorph.position", points { $0.controlPosition }), (controlLayer, "bounds", "modalMorph.bounds", rects { $0.controlBounds }),
                (controlLayer, "opacity", "modalMorph.opacity", numbers { $0.controlOpacity }),
            ]
        }

        LoomLayerTransaction.begin(animated: false)
        if perCorner { bubble.mask = maskLayer }
        for track in tracks { track.layer.setValue(track.values.last, forKey: track.path) }
        LoomLayerTransaction.commit()

        if let landingLayer {
            LoomLayerTransaction.begin(animated: false)
            let travel = keyframes("position", points { $0.landingOffset ?? .zero })
            travel.isAdditive = true
            landingLayer.add(travel, forKey: "modalMorph.liveControl")
            landingLayer.isHidden = false
            if let dimLayer = views.hostLayer, let dimColor = dimLayer.presentation()?.backgroundColor ?? dimLayer.backgroundColor {
                let colors = frames.map { Self.faded(dimColor, $0.dimOpacity) }
                dimLayer.backgroundColor = colors.last
                dimLayer.add(keyframes("backgroundColor", colors), forKey: "modalMorph.dim")
            }
            LoomLayerTransaction.commit()
        }

        for (layer, path, key, values) in tracks {
            let animation = keyframes(path, values)
            if layer === bubble, path == "position" {
                animation.delegate = settings.makeDelegate({ [weak self, completion] _ in
                    if let self {
                        let ending = self.player.use { loom_modal_end($0, track.generation, false) }
                        guard !ending.outdated else { return }
                        self.complete(ending)
                    }
                    completion()
                })
            }
            layer.add(animation, forKey: key)
        }
    }

    private static func faded(_ color: CGColor, _ opacity: CGFloat) -> CGColor {
        color.copy(alpha: color.alpha * opacity) ?? color
    }

    private static func cornerPath(_ rect: CGRect, _ radii: ModalMorphCorners) -> CGPath {
        let path = CGMutablePath()
        let minx = rect.minX, midx = rect.midX, maxx = rect.maxX
        let miny = rect.minY, midy = rect.midY, maxy = rect.maxY
        path.move(to: CGPoint(x: minx, y: midy))
        path.addArc(tangent1End: CGPoint(x: minx, y: miny), tangent2End: CGPoint(x: midx, y: miny), radius: radii.bottomLeft)
        path.addArc(tangent1End: CGPoint(x: maxx, y: miny), tangent2End: CGPoint(x: maxx, y: midy), radius: radii.bottomRight)
        path.addArc(tangent1End: CGPoint(x: maxx, y: maxy), tangent2End: CGPoint(x: midx, y: maxy), radius: radii.topRight)
        path.addArc(tangent1End: CGPoint(x: minx, y: maxy), tangent2End: CGPoint(x: minx, y: midy), radius: radii.topLeft)
        path.closeSubpath()
        return path
    }

    private func complete(_ ending: LoomModalEnding) {
        guard ending.restore else { return }
        isOpening = false
        landingLayer?.removeAnimation(forKey: "modalMorph.liveControl")
        if ending.show { views.showModal() }
        if let content = views.contentLayer {
            for key in ["modalMorph.position", "modalMorph.transform", "modalMorph.opacity"] { content.removeAnimation(forKey: key) }
            content.transform = CATransform3DIdentity
            content.opacity = 1
        }
        views.returnContent()
        if ending.remove { views.remove() }
    }

    public func cancel() {
        let ending = player.use { loom_modal_end($0, 0, true) }
        views.bubble.removeAnimation(forKey: "modalMorph.position")
        complete(ending)
    }
}

public final class LoomGlassLensLayerStack {
    private typealias Policy = LoomGlassLensStackPolicy

    public static let renderOutset = LoomGlassLensFilterConfiguration.renderOutset

    public let backdrop: CALayer
    public let surface = CALayer()
    public let unlensedContent = CALayer()
    private let background: CALayer
    public let content = CALayer()
    private let foreground: CALayer
    private let highlight: CALayer
    private let contentMask = CAShapeLayer()
    private let backdropField: CALayer
    private let backgroundField: CALayer
    private let contentField: CALayer
    private let foregroundField: CALayer

    public init?(
        makeLayer: (String) -> CALayer,
        makeEffect: (String) -> NSObject,
        makeFilter: (String, Set<String>) -> NSObject?,
        hasSetter: (NSObject, String) -> Bool,
        highlightMatrix: () -> NSValue,
        white: CGColor,
        clear: CGColor,
        black: CGColor
    ) {
        guard let backgroundFilter = makeFilter(Policy.backgroundFilter, LoomGlassLensFilterConfiguration.requiredBackgroundInputs),
              let foregroundFilter = makeFilter(Policy.foregroundFilter, LoomGlassLensFilterConfiguration.foregroundInputs),
              let highlightFilter = makeFilter(Policy.highlightFilter, Policy.highlightInputs),
              let backdropDisplacement = makeFilter(Policy.displacementFilter, Policy.displacementInputs),
              let contentDisplacement = makeFilter(Policy.displacementFilter, Policy.displacementInputs) else {
            return nil
        }
        backdrop = makeLayer(Policy.backdropLayer)
        background = makeLayer(Policy.backdropLayer)
        foreground = makeLayer(Policy.backdropLayer)
        let backdropEffect = makeEffect(Policy.displacementEffect)
        let contentEffect = makeEffect(Policy.displacementEffect)
        for effect in [backdropEffect, contentEffect] {
            for (key, value) in Policy.displacementDefaults { effect.setValue(value, forKey: key) }
        }
        func shape(effect: NSObject, name: String) -> CALayer {
            let field = makeLayer(Policy.fieldLayer)
            field.name = name
            field.frame = .zero
            field.setValue(effect, forKey: "effect")
            field.setValue(0.0, forKey: "smoothness")
            let element = makeLayer(Policy.elementLayer)
            element.frame = field.bounds
            element.cornerRadius = 0
            element.setValue(Policy.elementMode, forKey: "mode")
            element.setValue(Policy.elementOperation, forKey: "operation")
            field.addSublayer(element)
            return field
        }
        backdropField = shape(effect: backdropEffect, name: Policy.backdrop.field)
        contentField = shape(effect: contentEffect, name: Policy.content.field)
        func output() -> NSObject {
            let effect = makeEffect(Policy.outputEffect)
            for (key, value) in Policy.outputDefaults(renderOutset: Self.renderOutset) {
                effect.setValue(value, forKey: key)
            }
            return effect
        }
        backgroundField = shape(effect: output(), name: Policy.background.field)
        foregroundField = shape(effect: output(), name: Policy.foreground.field)
        let highlightEffect = makeEffect(Policy.highlightEffect)
        highlightEffect.setValue(white, forKey: "keyColor")
        highlightEffect.setValue(white, forKey: "fillColor")
        for (key, value) in LoomGlassLensFilterConfiguration.highlightDefaults {
            if hasSetter(highlightEffect, key) { highlightEffect.setValue(value, forKey: key) }
        }
        highlight = shape(effect: highlightEffect, name: Policy.highlightName)
        highlightFilter.setValue(highlightMatrix(), forKey: "inputColorMatrix")
        highlightFilter.setValue(Policy.inputClamp, forKey: "inputClamp")
        highlight.filters = [highlightFilter]
        for (filter, binding, field) in [
            (backgroundFilter, Policy.background, backgroundField),
            (foregroundFilter, Policy.foreground, foregroundField),
            (backdropDisplacement, Policy.backdrop, backdropField),
            (contentDisplacement, Policy.content, contentField),
        ] {
            filter.setValue(binding.name, forKey: "name")
            filter.setValue(field.name!, forKey: Policy.sourceInput)
        }
        let backgroundKeys = Set(backgroundFilter.value(forKey: "inputKeys") as? [String] ?? [])
        func setBackground(_ value: Any, forKey key: String) {
            if backgroundKeys.contains(key) { backgroundFilter.setValue(value, forKey: key) }
        }
        for key in LoomGlassLensFilterConfiguration.backgroundZeroInputs {
            setBackground(0.0, forKey: key)
        }
        for key in LoomGlassLensFilterConfiguration.backgroundUnitInputs {
            setBackground(1.0, forKey: key)
        }
        setBackground(clear, forKey: "inputFaceColorMatrixFillColor")
        setBackground(black, forKey: "inputShadowColorMatrixFillColor")
        setBackground(NSValue(size: Policy.shadowOffset), forKey: "inputShadowOffset")
        for (key, value) in LoomGlassLensFilterConfiguration.backgroundDefaults {
            setBackground(value, forKey: key)
        }
        for (key, value) in LoomGlassLensFilterConfiguration.foregroundDefaults {
            foregroundFilter.setValue(value, forKey: key)
        }
        backdropDisplacement.setValue(Policy.initialAmount, forKey: Policy.amountInput)
        contentDisplacement.setValue(Policy.initialAmount, forKey: Policy.amountInput)
        backdrop.filters = [backdropDisplacement]
        background.filters = [backgroundFilter]
        content.filters = [contentDisplacement]
        foreground.filters = [foregroundFilter]
        backdrop.addSublayer(backdropField)
        background.addSublayer(backgroundField)
        content.addSublayer(contentField)
        foreground.addSublayer(foregroundField)
        contentField.zPosition = Policy.contentFieldZPosition
        unlensedContent.name = Policy.unlensedContentName
        for layer in [surface, content, contentMask, unlensedContent] {
            layer.anchorPoint = .zero
            layer.masksToBounds = false
        }
        content.mask = contentMask
        contentMask.fillColor = black
        for layer in [background, content, foreground, highlight] { surface.addSublayer(layer) }
    }

    public func update(frame: CGRect, progress: CGFloat, canvasSize: CGSize, scale: CGFloat, animation: LoomGlassLensAnimation) {
        let layout = LoomGlassLensLayout(frame: LoomRect(frame), progress: progress, canvasSize: LoomSize(canvasSize),
                                         scale: scale, renderOutset: Self.renderOutset)
        let bounds = layout.contentBounds.cgRect
        let fieldBounds = layout.fieldBounds.cgRect
        unlensedContent.frame = layout.unlensedContentFrame.cgRect
        animation.frame(backdrop, layout.backdropFrame.cgRect, boundsOrigin: fieldBounds.origin)
        animation.frame(surface, layout.surfaceFrame.cgRect)
        for layer in [backdrop, background, foreground, highlight] {
            animation.update(layer, key: "opacity", value: layout.opacity)
        }
        for layer in [content, contentMask] {
            animation.frame(layer, bounds)
            layer.contentsScale = layout.scale
        }
        for layer in [background, foreground] {
            animation.frame(layer, fieldBounds, boundsOrigin: fieldBounds.origin)
            layer.contentsScale = layout.scale
        }
        for field in [backdropField, backgroundField, contentField, foregroundField, highlight] {
            animation.frame(field, fieldBounds, boundsOrigin: fieldBounds.origin)
            field.contentsScale = layout.scale
            if let shape = field.sublayers?.first {
                animation.frame(shape, bounds)
                animation.update(shape, key: "cornerRadius", value: layout.cornerRadius)
                shape.contentsScale = layout.scale
            }
        }
        for layer in [backdrop, background, foreground] { layer.setValue(layout.scale, forKey: "scale") }
        animation.update(contentMask, key: "path", value: CGPath(roundedRect: bounds, cornerWidth: layout.cornerRadius,
                                                               cornerHeight: layout.cornerRadius, transform: nil))
        for update in Policy.apply(layout: layout) {
            let layer: CALayer
            switch update.target {
            case .backdrop: layer = backdrop
            case .backdropField: layer = backdropField
            case .background: layer = background
            case .content: layer = content
            case .contentField: layer = contentField
            case .foreground: layer = foreground
            }
            animation.update(layer, key: update.keyPath, value: update.value)
        }
    }
}

public enum LoomGlassLensAnimation {
    case immediate
    case animated(duration: TimeInterval, timingFunction: CAMediaTimingFunctionName)
    case spring(duration: TimeInterval)

    private typealias Plan = LoomGlassLensAnimationUpdatePlan

    private var animationDuration: TimeInterval? {
        switch self {
        case .immediate: return nil
        case let .animated(duration, _), let .spring(duration): return Plan.duration(duration)
        }
    }

    public var duration: TimeInterval { animationDuration ?? 0 }

    public func update(_ layer: CALayer, key: String, value: Any) {
        let plan = Plan.update(current: layer.value(forKeyPath: key), next: value, duration: animationDuration) {
            let existing = layer.animation(forKey: key) as? CABasicAnimation
            return Plan.previous(hasExistingAnimation: existing != nil,
                                 presentation: layer.presentation()?.value(forKeyPath: key),
                                 existingFromValue: existing?.fromValue, current: layer.value(forKeyPath: key))
        }
        switch plan.action {
        case .noOp:
            return
        case .clearAnimationAndStop:
            layer.removeAnimation(forKey: key)
            return
        case .setImmediateWithoutAnimation, .animate:
            layer.setValue(value, forKeyPath: key)
            layer.removeAnimation(forKey: key)
        }
        guard case .animate = plan.action else { return }
        let animation: CABasicAnimation
        switch self {
        case .immediate:
            return
        case let .animated(duration, timingFunction):
            animation = CABasicAnimation(key, seconds: duration, curve: .init(name: timingFunction))
        case let .spring(duration):
            animation = CASpringAnimation.navigation(keyPath: key, duration: duration)
        }
        animation.fromValue = plan.previous
        animation.toValue = value
        layer.add(animation, forKey: key)
    }

    public func frame(_ layer: CALayer, _ frame: CGRect, boundsOrigin: CGPoint = .zero) {
        let bounds = CGRect(origin: boundsOrigin, size: frame.size)
        if case .immediate = self {
            if layer.position != frame.origin { layer.position = frame.origin }
            if layer.bounds != bounds { layer.bounds = bounds }
            layer.removeAnimation(forKey: "position")
            layer.removeAnimation(forKey: "bounds")
            return
        }
        update(layer, key: "position", value: NSValue(point: frame.origin))
        update(layer, key: "bounds", value: NSValue(rect: bounds))
    }
}

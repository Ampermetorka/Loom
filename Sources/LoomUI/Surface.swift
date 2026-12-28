import Foundation
import LoomCore
import LoomCoreAnimationCA
import LoomGeometry

extension Renderer: LoomTextLayerHost, LoomImageLayerHost, LoomTransitionHost, LoomPlaybackHost, LoomPointerLayerHost, LoomRowLayerHost {
    func detachRestingRow(_ row: Element) { detach(row) }
    func didDrawLiveText() { counters.liveTextDrawn &+= 1 }
    var limits: LoomLimits { LoomLimits.of(trust) }

    func applySurface(_ l: LoomLayer, _ e: Element) {
        let s = e.style
        let anchor = s.transformAnchor
        if l.modelAnchorPoint != anchor { l.anchorPoint = anchor }
        if s.blend != (l.surface?.blend ?? "") {
            switch LoomBlendMode.filter(s.blend) {
            case let .named(key): l.compositingFilter = key
            case let .filter(key): l.compositingFilter = LoomBackdropFilter.blend(named: key)
            case nil: l.compositingFilter = nil
            }
            let surface = l.surfaceIfNeeded()
            surface.blend = s.blend
            if surface.isEmpty { l.surface = nil }
            if !s.blend.isEmpty, let host = l.superlayer { LoomSurfaceValues.blendThrough(host) }
        }
        if s.sampling != (l.surface?.sampling ?? "") {
            LoomSurfaceValues.applySampling(s.sampling, to: l)
            if let hosted = l.hosted?.layer { LoomSurfaceValues.applySampling(s.sampling, to: hosted) }
            let surface = l.surfaceIfNeeded()
            surface.sampling = s.sampling
            if surface.isEmpty { l.surface = nil }
        }
        if s.alphaMorphology != .null || l.surface?.morphology != nil { applyMorphology(l, s) }
        if s.pointerTransform != .null || l.surface?.pointer != nil { bindPointer(l, e) }
        e.withStyle { applyBackdropSurface(l, LoomBackdropStyle($0), element: e) }
        applyTiming(l, s)
        applyReplicator(l, e)
        applyScene(l, e)
        applyEmitter(l, e)
    }

    func applyBackdropSurface(_ l: LoomLayer, _ s: LoomBackdropStyle, element: Element? = nil) {
        applyBackdrop(l, s.backdrop)
        applyGlass(l, s, element)
        applyMaterial(l, s)
        applyVariableBlur(l, s.backdrop)
        applyDisplacement(l, s.backdrop)
    }

    private func applyBackdrop(_ l: LoomLayer, _ backdrop: Value) {
        guard let plan = LoomBackdropPlan(backdrop, limit: limits.blur) else {
            if l.modelHasBackgroundFilters { l.backgroundFilters = nil }
            return
        }
        var filters: [Any] = []
        if plan.blur > 0, let blur = LoomAlphaFilter.blur(plan.blur) { filters.append(blur) }
        if plan.adjustsColor, let color = LoomBackdropFilter.colorControls(saturation: plan.saturation, brightness: plan.brightness) {
            filters.append(color)
        }
        l.backgroundFilters = filters
        l.masksToBounds = true
    }

    private func applyTiming(_ l: LoomLayer, _ s: ElementStyle) {
        if let scrub = s.scrub, let k = l.keyframes ?? s.keyframes {
            if l.speed != 0 { l.speed = 0 }
            let t = CFTimeInterval(max(0, min(1, scrub))) * k.duration
            if l.timeOffset != t { l.timeOffset = t }
        } else {
            let speed = Float(max(0, min(s.speed, 100)))
            if l.speed != speed { l.speed = speed }
            if l.timeOffset != CFTimeInterval(s.timeOffset) { l.timeOffset = CFTimeInterval(s.timeOffset) }
        }
        let begin = s.beginTime
        if begin != (l.surface?.beginTime ?? 0) {
            l.surfaceIfNeeded().beginTime = begin
            l.beginTime = begin > 0 ? CACurrentMediaTime() + CFTimeInterval(min(Double(begin), limits.duration)) : 0
        }
    }

    private func applyReplicator(_ l: LoomLayer, _ e: Element) {
        let v = e.style.replicate
        guard let copies = LoomReplicas(v, limit: limits.replicas) else {
            if let r = l.surface?.replicator {
                r.retireFromSuperlayer()
                l.surface?.replicator = nil
                l.surface?.hostChanged = true
            }
            return
        }
        let surface = l.surfaceIfNeeded()
        let r: LoomReplicatorLayer
        if let existing = surface.replicator {
            r = existing
        } else {
            r = LoomReplicatorLayer()
            r.contentsScale = scale
            l.addSublayer(r)
            surface.replicator = r
            surface.hostChanged = true
        }
        r.frame = l.bounds
        r.instanceCount = copies.count
        var t = CATransform3DIdentity
        if copies.x != 0 || copies.y != 0 { t = CATransform3DTranslate(t, copies.x, copies.y, 0) }
        if copies.rotation != 0 { t = CATransform3DRotate(t, copies.rotation, 0, 0, 1) }
        if copies.scale != 1 { t = CATransform3DScale(t, copies.scale, copies.scale, 1) }
        r.instanceTransform = t
        r.instanceDelay = copies.delay
        r.instanceAlphaOffset = Float(copies.opacityStep)
    }

    private func applyScene(_ l: LoomLayer, _ e: Element) {
        guard e.kind == .scene3D, e.style.scene3d == .null else { return }
        let surface = l.surfaceIfNeeded()
        let scene: LoomTransformLayer
        if let existing = surface.scene {
            scene = existing
        } else {
            scene = LoomTransformLayer()
            l.addSublayer(scene)
            surface.scene = scene
            surface.hostChanged = true
        }
        scene.frame = l.bounds
        let perspective = LoomSurfaceValues.number(e.style.transform, "perspective", default: 800)
        var t = CATransform3DIdentity
        if perspective > 0 { t.m34 = -1 / perspective }
        l.sublayerTransform = t
    }

    func applyEmitter(_ l: LoomLayer, _ e: Element, hosted: Bool = false) {
        let v = e.style.particles
        let spriteKit = effectBudget == nil && LoomParticles.usesSpriteKit(e)
        guard hosted || !restingRows.isOn, (v != .null || e.kind == .particles) && !spriteKit else {
            l.surface?.emitter?.retireFromSuperlayer()
            l.surface?.emitter = nil
            return
        }
        let surface = l.surfaceIfNeeded()
        let dustMode: LoomMediaDustLayer.Mode? = LoomSurfaceValues.field(v, "style")?.text == "spoiler"
            ? (LoomSurfaceValues.field(v, "stationary")?.isTruthy == true ? .stationary : .moving)
            : nil
        if let old = surface.emitter, (old as? LoomMediaDustLayer)?.mode != dustMode {
            old.retireFromSuperlayer()
            surface.emitter = nil
        }
        if let dustMode {
            applyMediaDust(l, surface, mode: dustMode, revealed: LoomSurfaceValues.field(v, "revealed")?.isTruthy ?? false)
            return
        }
        let emitter = surface.emitter ?? LoomEmitterLayer()
        if surface.emitter == nil {
            l.addSublayer(emitter)
            surface.emitter = emitter
            if particleEmitters == nil { particleEmitters = .weakObjects() }
            particleEmitters?.add(emitter)
            if dustFrozen { SpoilerDust.freeze(emitter, true) }
        }
        emitter.frame = l.bounds
        let area = LoomParticles.area(v, in: l.bounds.size)
        emitter.emitterPosition = area.center
        emitter.emitterSize = area.size
        emitter.emitterShape = CAEmitterLayerEmitterShape(rawValue: LoomSurfaceValues.field(v, "shape")?.text ?? "point")
        emitter.emitterMode = CAEmitterLayerEmitterMode(rawValue: LoomSurfaceValues.field(v, "mode")?.text ?? "volume")
        emitter.renderMode = CAEmitterLayerRenderMode(rawValue: LoomSurfaceValues.field(v, "renderMode")?.text ?? "unordered")
        let playing = LoomParticles.isPlaying(v), specs = LoomParticles.cells(v)
        let colors = specs.map { theme.color(LoomParticleCell.color($0, defaults: v) ?? e.style.foreground, default: "white") }
        let keyframes = LoomParticleColors.keyframes(v, theme: theme)
        let resolved = String(describing: (colors.map { $0.components ?? [] }, keyframes))
        let signature: Value = .list([LoomParticles.unplaced(v), .string(e.style.image), .string(resolved)])
        guard emitter.signature != signature else {
            if emitter.playing != playing {
                emitter.playing = playing
                burst(emitter, seconds: emitter.burstSeconds)
            }
            return
        }
        emitter.signature = signature
        let asked = LoomParticles.duration(v)
        let seconds = effectBudget.map { min(asked ?? $0.emitterSeconds, $0.emitterSeconds) } ?? asked.map { min($0, limits.duration) }
        let cap = Double(effectBudget.map { min(limits.particles, $0.emitterParticles) } ?? limits.particles)
        let described = LoomParticles.configuredCells(v, image: e.kind == .particles ? e.style.image : "", maxDuration: limits.duration, maxParticles: cap, maxLife: effectBudget?.emitterLifetime, burst: seconds) { $0.lifetime }
        let cells = zip(described, colors).map { cell($0, color: $1) }
        if LoomParticleColors.apply(keyframes, to: emitter) { LoomParticleColors.start(keyframes, on: cells) }
        else { LoomParticleColors.approximate(keyframes, on: cells) }
        emitter.emitterCells = cells
        emitter.beginTime = CACurrentMediaTime()
        (emitter.playing, emitter.burstSeconds) = (playing, seconds)
        burst(emitter, seconds: seconds)
    }

    static let burstKey = "loom.burst"

    private func burst(_ emitter: LoomEmitterLayer, seconds: Double?) {
        emitter.removeAnimation(forKey: Renderer.burstKey)
        emitter.birthRate = emitter.playing && seconds == nil ? 1 : 0
        guard emitter.playing, let seconds else { return }
        if effectBudget != nil, !emitterGate.take((hostView as? LoomView)?.userActions ?? 0) { return }
        let a = CABasicAnimation("birthRate", from: 1, to: 1, seconds: max(LoomParticles.minimumBurstDuration, seconds))
        emitter.add(a, forKey: Renderer.burstKey)
    }

    private func applyMediaDust(_ l: LoomLayer, _ surface: LoomSurface, mode: LoomMediaDustLayer.Mode, revealed: Bool) {
        let existing = surface.emitter as? LoomMediaDustLayer
        let dust = existing ?? LoomMediaDustLayer(mode: mode)
        if existing == nil {
            dust.windowFrozen = dustFrozen
            l.addSublayer(dust)
            surface.emitter = dust
            if mediaDust == nil { mediaDust = .weakObjects() }
            mediaDust?.add(dust)
        }
        dust.layout(in: l.bounds, particles: trust == .untrusted ? limits.particles : nil)
        dust.setRevealed(revealed, animated: existing != nil)
        if existing == nil { cutMediaDust(dust) }
    }

    func cutMediaDust() {
        for d in mediaDust?.allObjects ?? [] { cutMediaDust(d) }
    }

    private func cutMediaDust(_ dust: LoomMediaDustLayer) {
        guard dust.mode == .moving, let host = dust.superlayer as? LoomLayer, let e = host.owner else { return }
        var rects: [(CGRect, CGFloat)] = []
        func collect(_ x: Element) {
            for c in x.children {
                if c.kind.isTransparent {
                    collect(c)
                } else if let cl = c.renderObject as? CALayer, cl.superlayer === host, !cl.isHidden {
                    rects.append((cl.frame, cl.cornerRadius))
                }
            }
        }
        collect(e)
        dust.cut(rects)
    }

    private func cell(_ spec: LoomParticleCell, color: CGColor) -> CAEmitterCell {
        let c = CAEmitterCell()
        c.birthRate = Float(spec.birthRate)
        (c.lifetime, c.lifetimeRange) = (Float(spec.lifetime), Float(spec.lifetimeRange))
        (c.velocity, c.velocityRange) = (CGFloat(spec.velocity), CGFloat(spec.velocityRange))
        (c.emissionLongitude, c.emissionRange) = (CGFloat(spec.direction), CGFloat(spec.emissionRange))
        (c.spin, c.spinRange) = (CGFloat(spec.spin), CGFloat(spec.spinRange))
        (c.scale, c.scaleRange, c.scaleSpeed) = (CGFloat(spec.scale), CGFloat(spec.scaleRange), CGFloat(spec.scaleSpeed))
        (c.alphaSpeed, c.alphaRange) = (Float(spec.alphaSpeed), Float(spec.alphaRange))
        (c.xAcceleration, c.yAcceleration) = (CGFloat(spec.xAcceleration), CGFloat(spec.yAcceleration))
        c.color = color
        let range = Float(spec.colorRange)
        (c.redRange, c.greenRange, c.blueRange) = (range, range, range)
        let size = CGFloat(spec.size), name = spec.image
        c.contents = name.isEmpty ? Renderer.dot(size: size, scale: scale) : (theme.images?(name) ?? ImageLayer.render(name, size: CGSize(width: size, height: size), color: LoomTheme.rgb(0xFFFFFF), scale: scale, weight: nil))
        c.contentsScale = scale
        return c
    }

    static func dot(size: CGFloat, scale: CGFloat) -> CGImage? {
        let px = max(1, Int(size * scale))
        guard let bitmap = LoomBitmap(width: px, height: px, space: LoomRasterSpace.sRGB) else { return nil }
        let ctx = bitmap.context
        ctx.setFillColor(LoomTheme.rgb(0xFFFFFF))
        ctx.fillEllipse(in: CGRect(x: 0, y: 0, width: px, height: px))
        return bitmap.makeImage()
    }

    func maskHost(_ l: LoomLayer) -> CALayer {
        let surface = l.surfaceIfNeeded()
        let host = surface.maskHost ?? LoomMaskHostLayer()
        surface.maskHost = host
        LoomCaptureMask.install(host, on: l)
        return host
    }

    func resetSurface(_ l: LoomLayer) {
        if let s = l.surface {
            if s.pointer != nil { unbindPointer(l) }
            if !s.sampling.isEmpty {
                LoomSurfaceValues.applySampling("", to: l)
                if let hosted = l.hosted?.layer { LoomSurfaceValues.applySampling("", to: hosted) }
            }
            s.replicator?.retireFromSuperlayer()
            s.scene?.retireFromSuperlayer()
            s.emitter?.retireFromSuperlayer()
            if let g = s.glass { recycleGlass(g) }
            if let h = s.hostedGlass { recycleHostedGlass(h) }
            if let m = s.metalGlass { recycleMetalGlass(m, from: l) }
            if let m = s.metalGlassGroup { recycleMetalGlassGroup(m, from: l) }
            s.baked?.removeFromSuperlayer()
            if let g = s.glassGroup { recycleGlassGroup(g) }
            if let m = s.material { recycleMaterial(m) }
            if s.morphology != nil { l.shouldRasterize = false }
            s.variableBlur?.layer.removeFromSuperlayer()
            removeDisplacement(l)
            l.surface = nil
        }
        let center = CGPoint(x: 0.5, y: 0.5)
        if l.modelAnchorPoint != center { l.anchorPoint = center }
        if l.modelHasCompositingFilter { l.compositingFilter = nil }
        if l.modelHasBackgroundFilters { l.backgroundFilters = nil }
        if l.speed != 1 { l.speed = 1 }
        if l.timeOffset != 0 { l.timeOffset = 0 }
        if l.beginTime != 0 { l.beginTime = 0 }
        if l.modelHasSublayerTransform { l.sublayerTransform = CATransform3DIdentity }
    }
}

extension LoomParticleColors {
    static let channels: [(keyPath: String, value: (LoomParticleColorKeyframe) -> Double)] = [
        ("color.red", { $0.red }), ("color.green", { $0.green }), ("color.blue", { $0.blue }), ("color.alpha", { $0.alpha })
    ]

    static func keyframes(_ v: Value, theme: LoomTheme) -> [LoomParticleColorKeyframe] {
        LoomParticles.keyframes(v) { ref in
            let color = theme.color(ref, default: "white")
            guard let c = color.converted(to: LoomRasterSpace.sRGB, intent: .defaultIntent, options: nil)?.components, c.count >= 4 else { return (1, 1, 1, Double(color.alpha)) }
            return (Double(c[0]), Double(c[1]), Double(c[2]), Double(c[3]))
        }
    }

    static func behavior() -> NSObject? { SpoilerDust.behavior("valueOverLife") }

    static func apply(_ frames: [LoomParticleColorKeyframe], to emitter: CAEmitterLayer) -> Bool {
        guard !frames.isEmpty else {
            if emitter.value(forKey: behaviorsKey) != nil { emitter.setValue(nil, forKey: behaviorsKey) }
            return true
        }
        let locations = frames.map(\.time)
        var behaviors: [NSObject] = []
        for channel in channels {
            guard let b = behavior() else {
                emitter.setValue(nil, forKey: behaviorsKey)
                return false
            }
            b.setValue(channel.keyPath, forKey: "keyPath")
            b.setValue(frames.map { channel.value($0) }, forKey: "values")
            b.setValue(locations, forKey: "locations")
            behaviors.append(b)
        }
        emitter.setValue(behaviors, forKey: behaviorsKey)
        return true
    }

    static func start(_ frames: [LoomParticleColorKeyframe], on cells: [CAEmitterCell]) {
        guard let first = frames.first else { return }
        for c in cells { reset(c, to: first) }
    }

    private static func reset(_ c: CAEmitterCell, to frame: LoomParticleColorKeyframe) {
        c.color = CGColor(colorSpace: LoomRasterSpace.sRGB, components: [frame.red, frame.green, frame.blue, frame.alpha].map { CGFloat($0) })
        (c.redRange, c.greenRange, c.blueRange, c.alphaRange) = (0, 0, 0, 0)
        (c.redSpeed, c.greenSpeed, c.blueSpeed, c.alphaSpeed) = (0, 0, 0, 0)
    }

    static func approximate(_ frames: [LoomParticleColorKeyframe], on cells: [CAEmitterCell]) {
        for c in cells {
            guard let fade = LoomParticles.fade(frames, lifetime: Double(c.lifetime)) else { return }
            reset(c, to: fade.start)
            guard let speed = fade.speed else { continue }
            c.redSpeed = Float(speed.red)
            c.greenSpeed = Float(speed.green)
            c.blueSpeed = Float(speed.blue)
            c.alphaSpeed = Float(speed.alpha)
        }
    }
}

extension Renderer {
    static let cubeSettleCurve = CAMediaTimingFunction(name: .easeInEaseOut)
    static let cubeFadeCurve = CAMediaTimingFunction(name: .easeOut)

    func applyCube(_ e: Element, _ l: LoomLayer) {
        let id = ObjectIdentifier(l)
        let previous = cubes[id]
        guard let state = LoomCubeState(e.style.cube) else {
            if previous != nil {
                endCube(l)
                for element in LoomCubeGeometry.faces(of: e) {
                    guard let face = element.renderObject as? LoomLayer else { continue }
                    face.transform = CATransform3DIdentity
                    face.opacity = Float(element.style.opacity)
                    face.isDoubleSided = !element.style.hidesBackface
                }
            }
            return
        }
        let half = (state.box?.width ?? l.bounds.width) / 2
        let offset = LoomCubeGeometry.boxOffset(state, center: CGPoint(x: l.bounds.midX, y: l.bounds.midY))
        let settling = state.shouldSettle(from: previous)
        let sublayer = CATransform3D(LoomCubeGeometry.pivoted(LoomCubeGeometry.sublayerTransform(progress: state.progress, direction: state.direction, half: half), dx: offset.dx, dy: offset.dy))
        if !CATransform3DEqualToTransform(l.sublayerTransform, sublayer) { l.sublayerTransform = sublayer }
        if settling {
            let from = previous ?? 0
            cubeSettles[id] = from
            let start = CATransform3D(LoomCubeGeometry.pivoted(LoomCubeGeometry.sublayerTransform(progress: from, direction: state.direction, half: half), dx: offset.dx, dy: offset.dy))
            let settle = CABasicAnimation("sublayerTransform", from: NSValue(caTransform3D: start), to: NSValue(caTransform3D: sublayer), seconds: 0.25, curve: Renderer.cubeSettleCurve)
            l.add(settle, forKey: "cube")
        } else if !state.settle {
            l.removeAnimation(forKey: "cube")
        }
        cubes[id] = state.progress
        for (i, c) in LoomCubeGeometry.faces(of: e).enumerated() {
            if let face = c.renderObject as? LoomLayer { applyCubeFace(index: i, face, state, animated: settling, from: previous) }
        }
    }

    func endCube(_ l: LoomLayer) {
        cubes[ObjectIdentifier(l)] = nil
        l.removeAnimation(forKey: "cube")
        l.sublayerTransform = CATransform3DIdentity
    }

    func applyCubeFace(_ e: Element, _ l: LoomLayer) {
        guard let (p, i) = LoomCubeGeometry.face(of: e), let state = LoomCubeState(p.style.cube) else { return }
        applyCubeFace(index: i, l, state, animated: false, from: nil)
    }

    private func applyCubeFace(index: Int, _ l: LoomLayer, _ state: LoomCubeState, animated: Bool, from previous: CGFloat?) {
        if l.isDoubleSided { l.isDoubleSided = false }
        let offset = LoomCubeGeometry.boxOffset(state, center: l.position)
        let t = CATransform3D(LoomCubeGeometry.pivoted(LoomCubeGeometry.faceTransform(index: index, width: state.box?.width ?? l.bounds.width, direction: state.direction), dx: offset.dx, dy: offset.dy))
        let opacity = state.faceOpacity(index, at: state.progress)
        if !CATransform3DEqualToTransform(l.transform, t) { l.transform = t }
        let from = previous.map { state.faceOpacity(index, at: $0) } ?? opacity
        if l.modelOpacity != opacity { l.opacity = opacity }
        if animated, from != opacity {
            let fade = CABasicAnimation("opacity", from: from, to: opacity, seconds: 0.25, curve: Renderer.cubeFadeCurve)
            l.add(fade, forKey: "cubeFade")
        }
    }
}

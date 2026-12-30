import Foundation
import LoomCore

setvbuf(stdout, nil, _IOLBF, 0)

func d(_ value: Double) -> String {
    let text = String(value.bitPattern, radix: 16)
    return String(repeating: "0", count: 16 - text.count) + text
}

func f(_ value: Float) -> String {
    let text = String(value.bitPattern, radix: 16)
    return String(repeating: "0", count: 8 - text.count) + text
}

func ds(_ values: [Double]) -> String { values.map(d).joined(separator: " ") }
func fs(_ values: [Float]) -> String { values.map(f).joined(separator: " ") }
func b(_ value: Bool) -> String { value ? "1" : "0" }
func opt(_ value: Double?) -> String { value.map(d) ?? "-" }

struct Tokens {
    var words: [Substring]
    var index = 0
    init(_ line: String) { words = line.split(separator: " ", omittingEmptySubsequences: true) }
    var isDone: Bool { index >= words.count }
    mutating func word() -> Substring { defer { index += 1 }; return words[index] }
    mutating func double() -> Double { Double(bitPattern: UInt64(word(), radix: 16)!) }
    mutating func optionalDouble() -> Double? { let w = word(); return w == "-" ? nil : Double(bitPattern: UInt64(w, radix: 16)!) }
    mutating func int() -> Int { Int(word())! }
    mutating func flag() -> Bool { word() == "1" }
    mutating func float() -> Float { Float(bitPattern: UInt32(word(), radix: 16)!) }
    mutating func doubles(_ n: Int) -> [Double] { (0..<n).map { _ in double() } }
}

func rect(_ r: CGRect) -> String { ds([r.origin.x, r.origin.y, r.size.width, r.size.height].map(Double.init)) }
func point(_ p: CGPoint) -> String { ds([Double(p.x), Double(p.y)]) }

func spring(_ t: inout Tokens) -> MetalGlassSpring { MetalGlassSpring(response: t.double(), dampingFraction: t.double()) }

func pressState(_ s: MetalGlassPress.State) -> String {
    [d(s.scale), point(s.glowCenter), d(s.glowSize), d(s.glowBaseSize), d(s.glowLimit), b(s.glowIsWhite), d(s.glowOpacity), d(s.bigGlowOpacity), b(s.active)].joined(separator: " ")
}

func grid(_ t: inout Tokens) -> MetalGlassSegmentedLens.FrameGrid? {
    switch t.word() {
    case "n": return nil
    case "p": return MetalGlassSegmentedLens.FrameGrid(origin: t.double(), period: t.double())
    default:
        let count = t.int()
        return MetalGlassSegmentedLens.FrameGrid(targets: t.doubles(count))
    }
}

func model(_ t: inout Tokens) -> String {
    switch t.word() {
    case "ev":
        let s = spring(&t), d0 = t.double(), v0 = t.double(), tau = t.double()
        let e = s.evaluate(d0: d0, v0: v0, tau: tau)
        return ds([e.d, e.v, s.omega0, s.stiffness, s.damping])
    case "st":
        let s = spring(&t), d0 = t.double(), v0 = t.double(), eps = t.double()
        return d(s.settleTime(d0: d0, v0: v0, eps: eps))
    case "fx":
        let spring = MetalGlassSpring.flex(width: t.double())
        return ds([spring.response, spring.dampingFraction])
    case "sv":
        var v = MetalGlassSpringValue(t.double(), spring: spring(&t))
        var out: [String] = []
        while !t.isDone {
            switch t.word() {
            case "R": v.retarget(t.double(), spring: spring(&t), at: t.double(), quantum: t.double())
            case "E": v.end(after: t.double())
            case "S": v.set(t.double(), velocity: t.double(), at: t.double())
            default:
                let time = t.double(), word = t.word(), steps: Int? = word == "-" ? nil : Int(word)
                out.append(ds([v.value(at: time), v.rawValue(at: time), v.velocity(at: time), v.displacement(tau: time), v.value(at: time, steps: steps), v.rawValue(at: time, steps: steps)])
                           + " " + b(v.ended(at: time)) + b(v.ended(at: time, steps: steps)) + b(v.isSettled(at: time, eps: 1e-3)))
            }
        }
        return out.joined(separator: " ")
    case "pr":
        var press: MetalGlassPress
        if t.word() == "w" { press = MetalGlassPress(width: t.double(), height: t.double()) } else {
            press = MetalGlassPress(pressedScale: t.double(), glowLevel: t.double(), bigGlowLevel: t.double(), pressSpring: spring(&t), releaseSpring: spring(&t))
        }
        press.settleEpsilon = (t.double(), t.double())
        press.presentationLeaks = t.flag()
        press.dragGlowDistance = t.double()
        press.releaseCutoff = t.optionalDouble()
        press.nextPressUnanimated = t.flag()
        press.pressLead = t.double()
        press.glowBaseSize = t.double()
        press.frameGrid = grid(&t)
        var out: [String] = []
        while !t.isDone {
            switch t.word() {
            case "P": press.press(at: CGPoint(x: t.double(), y: t.double()), time: t.double())
            case "D": press.drag(to: CGPoint(x: t.double(), y: t.double()), time: t.double())
            case "U": press.endPress(at: CGPoint(x: t.double(), y: t.double()), time: t.double())
            case "F": if let g = grid(&t) { press.follow(g) }
            default: out.append(pressState(press.state(at: t.double())) + " " + b(press.pressed) + b(press.droppedOnRelease))
            }
        }
        return out.joined(separator: " ")
    case "gs":
        let width = t.double(), height = t.double(), scale = t.double()
        let lens = CGRect(x: t.double(), y: t.double(), width: t.double(), height: t.double())
        let stretch: [Double]? = t.flag() ? [1, 1, t.double(), t.double()] : nil
        let canvas = [t.double(), t.double()]
        let little = MetalGlassPress.glowLevels(width: width)
        let a = MetalGlassPress.lensSourceSize(lens: lens, scale: scale), c = MetalGlassPress.tabLensSourceSize(lens: lens, stretch: stretch, canvas: canvas, scale: scale)
        let shadow = MetalGlassPress.littleGlowShadow(side: width)
        return ds([MetalGlassPress.glowSide(width: width, height: height), MetalGlassPress.pressedScale(width: width, height: height), little.little, little.big,
                   Double(a.width), Double(a.height), Double(c.width), Double(c.height), shadow.sigma, shadow.amplitude,
                   MetalGlassPress.releaseCutoff(width: width) ?? -1])
    case "fg":
        var g: MetalGlassSegmentedLens.FrameGrid
        var out: [String] = []
        switch t.word() {
        case "t":
            let count = t.int()
            guard let made = MetalGlassSegmentedLens.FrameGrid(targets: t.doubles(count)) else { return "nil" }
            g = made
            out.append(ds([g.origin, g.period]))
        default: g = MetalGlassSegmentedLens.FrameGrid(origin: t.double(), period: t.double())
        }
        g.callbackWindow = t.double()
        g.startOffset = t.double()
        while !t.isDone {
            switch t.word() {
            case "N": g.noteFrame(target: t.double(), timestamp: t.double(), period: t.optionalDouble(), limit: t.int())
            case "L": g.linkTimes = (0..<g.known.count).map { Double($0) * 0.0167 }
            default:
                let time = t.double(), n = t.int(), other = t.double()
                out.append([d(g.frame(after: time)), d(g.frame(before: time)), d(g.target(after: time, frames: n)), d(g.deliveredTarget(after: time, frames: n)),
                            b(g.delivered(other)), opt(g.lastTarget(notAfter: time)), g.linkSteps(from: time, to: other, rate: 1000).map(String.init) ?? "-", b(g.live)].joined(separator: " "))
            }
        }
        out.append(ds(g.known) + "|" + ds(g.linkTimes))
        return out.joined(separator: " ")
    case "ly":
        let size = MetalGlassSegmentSize(name: String(t.word()))!, count = t.int()
        let layout = MetalGlassSegmentedLayout(labels: (0..<count).map(String.init), advances: t.doubles(count), size: size)
        var out = [ds([layout.controlSize.width, layout.controlSize.height, size.height, size.pillInset, size.labelPadding, size.pillHeight, size.liftOutsetX, size.liftOutsetY, size.displacementHeight])]
        out.append(layout.textWidths.map(d).joined(separator: ","))
        out.append(layout.pillFrames.map(rect).joined(separator: ","))
        let selected = count == 0 ? 0 : t.int() % count, x = t.double()
        if count > 0 {
            out.append((0..<count).map { rect(layout.pressedFrame($0, selected: selected)) }.joined(separator: ","))
            out.append((0..<count).map { rect(layout.lifted(layout.pillFrames[$0])) }.joined(separator: ","))
            out.append(String(layout.segment(atX: x)))
            out.append((0..<count).map { point(layout.cloneAnchor($0)) }.joined(separator: ","))
            out.append((0..<count).map { rect(layout.slotFrame($0)) }.joined(separator: ","))
            out.append((0..<count).map { rect(layout.labelTextBox($0)) }.joined(separator: ","))
        }
        return out.joined(separator: " ")
    case "lens":
        let size = MetalGlassSegmentSize(name: String(t.word()))!, count = t.int()
        let layout = MetalGlassSegmentedLayout(labels: (0..<count).map(String.init), advances: t.doubles(count), size: size)
        let lens = MetalGlassSegmentedLens(layout: layout, selected: t.int())
        lens.frameGrid = grid(&t)
        var changes: [Int] = []
        lens.onSelectionChange = { changes.append($0) }
        var out: [String] = []
        while !t.isDone {
            switch t.word() {
            case "D": lens.mouseDown(x: t.double(), y: t.double(), time: t.double())
            case "G": lens.mouseDragged(x: t.double(), y: t.double(), time: t.double())
            case "U": lens.mouseUp(x: t.double(), y: t.double(), time: t.double())
            case "M": out.append(b(lens.pointerMoved(x: t.double(), time: t.double())))
            case "X": out.append(b(lens.pointerExited(time: t.double())))
            case "C": lens.cancel(time: t.double())
            case "S":
                let index = t.int(), animated = t.flag(), time = t.double(), word = t.word()
                lens.setSelected(index, animated: animated, time: time, frames: word == "-" ? nil : Int(word))
            default:
                let s = lens.state(at: t.double())
                out.append([rect(s.rect), d(s.p), b(s.lifted), String(s.selected), pressState(s.platter), b(s.animating), String(s.pillLayers), b(s.clonesGrouped), d(Double(s.lensScale.width)), d(Double(s.lensScale.height)), "c" + changes.map(String.init).joined(separator: ",")].joined(separator: " "))
                changes = []
            }
        }
        return out.joined(separator: " | ")
    case "lm":
        var springs = LoomGlassLensSprings(followsTabs: t.flag())
        let frames = grid(&t)
        func frameRect(_ t: inout Tokens) -> CGRect { let v = t.doubles(4); return CGRect(x: v[0], y: v[1], width: v[2], height: v[3]) }
        var out: [String] = []
        while !t.isDone {
            switch t.word() {
            case "P": springs.place(frameRect(&t), progress: t.double())
            case "M": springs.move(to: frameRect(&t), progress: t.double(), receipt: t.double())
            case "K":
                let replaying = t.flag(), timer = t.optionalDouble()
                springs.startQueued(replaying: replaying, grid: frames, timerTime: timer)
            case "S": springs.start(until: t.double())
            case "F": out.append(rect(springs.frame(at: t.double(), grid: frames)))
            case "X": out.append(rect(springs.flexed(frameRect(&t), at: t.double(), grid: frames)))
            case "R": out.append(d(springs.progress(at: t.double(), grid: frames)))
            case "O": out.append(d(springs.optics(at: t.double(), grid: frames)))
            case "Z": out.append(b(springs.isSettled(at: t.double())))
            case "D": springs.remove()
            default: out.append(b(springs.isPlaced))
            }
        }
        return out.joined(separator: " ")
    case "dp":
        let width = t.double(), height = t.double(), cells = t.int()
        let xs = t.doubles(cells), ys = t.doubles(cells)
        let rects = t.doubles(4 * t.int()), discs = t.doubles(3 * t.int())
        let placement = LoomDiscPlacement(width: width, height: height, xs: xs, ys: ys, rects: rects, discs: discs)
        func allowed(_ terms: Int) -> Bool {
            rects.count / 4 <= LoomDiscPlacement.obstacleLimit && discs.count / 3 <= LoomDiscPlacement.obstacleLimit && terms <= 16
                && xs.count * (rects.count / 4 + discs.count / 3 * (2 + terms)) <= LoomDiscPlacement.workLimit
        }
        var out: [String] = []
        while !t.isDone {
            switch t.word() {
            case "N":
                let tx = t.double(), ty = t.double(), reach = t.optionalDouble(), inset = t.double(), clearance = t.double()
                if !allowed(0) { out.append("-"); continue }
                out.append(placement.nearest(tx, ty, reach: reach, inset: inset, clearance: clearance).map { ds([$0.0, $0.1]) } ?? "-")
            case "B":
                let limit = t.double(), minimum = t.double(), room = t.doubles(3), ease = t.doubles(3)
                var terms: [LoomDiscPlacement.Weighted] = []
                for _ in 0..<t.int() {
                    let term: LoomDiscPlacement.Term
                    switch t.word() {
                    case "size": term = .size
                    case "distance": term = .distance(t.double(), t.double())
                    case "room": term = .room(t.double())
                    case "gap": term = .gap(spacing: t.double(), overlap: t.double(), cap: t.double())
                    case "balance": term = .balance(t.double(), t.double())
                    case "align": term = .align(t.double())
                    default: term = .noise(t.int())
                    }
                    terms.append(LoomDiscPlacement.Weighted(term: term, weight: t.double(), times: t.double()))
                }
                if terms.isEmpty || !allowed(terms.count) { out.append("-"); continue }
                out.append(placement.best(limit: limit, minimum: minimum, room: room, ease: ease, terms: terms).map { ds([$0.0, $0.1, $0.2]) } ?? "-")
            default:
                out.append(d(LoomDiscPlacement.noise(t.int())))
            }
        }
        return out.joined(separator: " ")
    case "ti":
        var out: [String] = []
        while !t.isDone {
            switch t.word() {
            case "S": out.append(ds(GlassTabInk.same))
            case "H": out.append(ds(GlassTabInk.highlight(dark: t.flag())))
            case "N": out.append(ds(GlassTabInk.neutral(dark: t.flag())))
            case "E":
                let dark = t.flag()
                out.append(ds(GlassTabInk.selected(t.doubles(t.int()), dark: dark)))
            default:
                let matrix = t.doubles(20), color = t.doubles(t.int())
                out.append(ds(GlassTabInk.blend(matrix, from: color, by: t.double())))
            }
        }
        return out.joined(separator: " | ")
    case "tr":
        let n = t.int(), color = t.doubles(n), dark = t.flag(), clear = t.flag(), key = t.flag()
        let tint = MetalGlassTintRule.tint(color: color, dark: dark, clear: clear, keyWindow: key)
        return ds(MetalGlassTintRule.matrix(color: color, dark: dark, clear: clear, keyWindow: key)) + " " + ds([tint.clamp, tint.fillOffset]) + " " + ds(tint.distances + tint.alphas + tint.bezier)
    case "s":
        var recipe = MetalGlassRecipe()
        recipe.dark = t.flag()
        recipe.style = t.flag() ? .clear : .regular
        recipe.keyWindow = t.flag()
        recipe.subdued = t.flag()
        recipe.interacting = t.flag()
        if t.flag() { recipe.tint = MetalGlassRecipe.systemBlueTint(dark: recipe.dark, alpha: t.double()) }
        recipe.smoothness = t.double()
        let canvas = t.doubles(2), scale = t.double(), layer = t.double()
        var frames: [(frame: [Double], cornerRadius: Double)] = []
        for _ in 0..<t.int() { frames.append((t.doubles(4), t.double())) }
        var scene = recipe.scene(name: "x", canvas: canvas, scale: scale, elements: frames, layerScale: layer)
        for _ in 0..<t.int() {
            let i = t.int()
            scene.elements[i].continuous = t.flag()
            scene.elements[i].gradientOvalization = t.double()
            scene.elements[i].stretch = CGSize(width: t.double(), height: t.double())
        }
        for _ in 0..<t.int() { let name = String(t.word()); scene.inputs.numbers[name] = t.optionalDouble() }
        for _ in 0..<t.int() { let key = String(t.word()); scene.inputs.colors[key] = t.doubles(4) }
        if t.flag() { scene.inputs.shadowOffset = t.doubles(2) }
        scene.backdropScale = t.double()
        scene.marginWidth = t.double()
        scene.scale = t.double()
        if t.flag() { scene.rim?.opacity = 0 }
        var o = scene.renderOptions
        o.captureSnap = String(t.word())
        o.pyramidApronK = t.double()
        o.pyramidReach = t.double()
        o.pyramidExtraOutset = t.double()
        o.pyramidCoversStretch = t.flag()
        o.pyramidYUp = t.flag()
        o.pyramidCaptureFormat = String(t.word())
        o.pyramidNoBaseMip = t.int()
        o.headroom = t.double()
        o.targetGamma = t.double()
        scene.renderOptions = o
        scene.shapeTransform = t.flag() ? t.doubles(4) : nil
        scene.originPx = t.doubles(2)
        let capture = MetalGlassCapture(scene: scene), plan = MetalGlassPyramidPlan(scene: scene)
        var out = [ds(scene.unionFrame), ds(capture.originPoints) + " " + String(capture.width) + " " + String(capture.height) + " " + d(capture.texelsPerPoint)]
        func ints(_ v: [Int]) -> String { v.map(String.init).joined(separator: ",") }
        out.append([d(plan.c), d(plan.cpx), b(plan.downsampleCapture), b(plan.yUp), ints(plan.windowTexels), ints(plan.capOrigin), ints(plan.capSize), ints(plan.l0Origin), ints(plan.dst0),
                    b(plan.noBaseMip), String(plan.mips), String(plan.nTop), d(plan.radiusL0), d(plan.apron), String(plan.grid), b(plan.captureHalf), ds(plan.extent),
                    b(plan.skipsPyramid), ints(plan.pyramidBounds), ints(plan.texCoordBase), ints(plan.capOriginCanvas),
                    ints(plan.l0OriginCanvas), ints(plan.storedSize), ds(plan.geometry.originPoints), String(plan.geometry.width), String(plan.geometry.height), d(plan.geometry.texelsPerPoint)].joined(separator: " "))
        let i = scene.inputs
        out.append(MetalGlassPacker.flags(i).name + " " + d(MetalGlassPacker.hdrFactor(i, headroom: scene.renderOptions.headroom)) + " " + ds([MetalGlassPacker.blurFillOpacities(i).lighten, MetalGlassPacker.blurFillOpacities(i).darken, MetalGlassPacker.blurFillOpacities(i).normal]) + " " + d(MetalGlassPacker.shadowVibrancyContribution(i)) + " " + d(MetalGlassPyramidPlan.maxBlurRadiusPoints(i)))
        if !scene.elements.isEmpty {
            out.append(fs(MetalGlassPacker.pack(scene: scene, capture: capture)))
            out.append(fs(MetalGlassPacker.pack(scene: scene, capture: plan.geometry)))
            let args = MetalGlassPacker.sdfArgs(scene.elements[0])
            out.append(fs(args.arg + args.tr + args.arg2))
        }
        let gamma = scene.renderOptions.targetGamma
        if let tint = scene.tint { out.append(fs(MetalGlassTintPacker.pack(tint, gamma: gamma)) + " " + fs(MetalGlassTintPacker.pack(tint, gamma: gamma, offscreen8: true))) }
        if let rim = scene.rim { out.append(fs(MetalGlassRimPacker.pack(rim, effectOffset: t.double(), gamma: gamma))) }
        let kind = t.word()
        let foreground = kind == "n" ? MetalGlassForeground.none : kind == "l" ? MetalGlassForeground.contentLensing : MetalGlassForeground()
        out.append(fs(MetalGlassForegroundPacker.pack(foreground, scale: scene.scale, width: capture.width, height: capture.height)))
        out.append(ints(MetalGlassForeground.contentOffscreen(glassPixels: t.doubles(4))))
        out.append(d(MetalGlassRecipe.edgeHighlight(scale: scene.scale)))
        return out.joined(separator: " ")
    case "sd":
        switch t.word() {
        case "m":
            let m = t.double(), dark = t.flag(), box = t.doubles(4), spacing = t.double()
            return ds([MetalGlassPathSDF.margin(m: m, dark: dark), MetalGlassPathSDF.groupClamp(m: m, spacing: spacing, dark: dark)]
                      + MetalGlassPathSDF.imageRect(box: box, dark: dark) + MetalGlassPathSDF.groupImageRect(box: box, m: m, spacing: spacing, dark: dark))
        case "u":
            let values = t.doubles(t.int())
            let size = MetalGlassPathSDF.pixelSize(width: t.double(), height: t.double(), scale: t.double())
            let a = t.int(), c = t.int(), e = t.int()
            return b(MetalGlassPathSDF.usable(values)) + " " + (size.map { "\($0.width),\($0.height)" } ?? "-") + " " + b(MetalGlassPathSDF.affordable(width: a, height: c, segments: e))
                + " " + MetalGlassPathSDF.jumps(width: a, height: c).map(String.init).joined(separator: ",")
        case "h":
            var values: [Float] = []
            while !t.isDone { values.append(t.float()) }
            return MetalGlassPathSDF.halves(values).map { String($0) }.joined(separator: ",") + " " + values.map { String(MetalGlassPathSDF.halfBits($0), radix: 16) }.joined(separator: ",")
        default:
            let tolerance = t.double(), limit = t.int(), scale = t.double(), cap = t.int()
            var steps: [MetalGlassPathSDF.Step] = []
            for _ in 0..<t.int() {
                switch t.word() {
                case "M": steps.append(.move(t.doubles(2)))
                case "L": steps.append(.line(t.doubles(2)))
                case "Q": steps.append(.quad(t.doubles(2), t.doubles(2)))
                case "C": steps.append(.cubic(t.doubles(2), t.doubles(2), t.doubles(2)))
                default: steps.append(.close)
                }
            }
            let segments = MetalGlassPathSDF.segments(steps, tolerance: tolerance, limit: limit)
            return (segments.map(fs) ?? "nil") + "|" + (segments.flatMap { MetalGlassPathSDF.intersections($0, stoppingAt: cap) }.map(String.init) ?? "-")
                + "|" + b(MetalGlassPathSDF.fillable(steps, scale: scale))
        }
    default:
        return "?"
    }
}

while let line = readLine() {
    var t = Tokens(line)
    print(model(&t))
}

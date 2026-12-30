import Foundation
import LoomCore

setvbuf(stdout, nil, _IOLBF, 0)

func hex(_ bytes: [UInt8]) -> String { bytes.map { String(format: "%02x", $0) }.joined() }
func number(_ word: Substring) -> Double? { word == "-" ? nil : Double(bitPattern: UInt64(word, radix: 16)!) }

struct Tokens {
    var words: [Substring]
    var index = 0
    init(_ line: String) { words = line.split(separator: " ", omittingEmptySubsequences: true) }
    var isDone: Bool { index >= words.count }
    mutating func word() -> Substring { defer { index += 1 }; return words[index] }
    mutating func double() -> Double { number(word())! }
    mutating func optionalDouble() -> Double? { number(word()) }
    mutating func int() -> Int { Int(word())! }
    mutating func flag() -> Bool { word() == "1" }
    mutating func doubles(_ n: Int) -> [Double] { (0 ..< n).map { _ in double() } }
}

func scene(_ t: inout Tokens) -> (MetalGlassScene, Double) {
    let dark = t.flag(), clear = t.flag(), key = t.flag(), subdued = t.flag(), interacting = t.flag()
    let tint: MetalGlassTint? = t.flag() ? MetalGlassRecipe.systemBlueTint(dark: dark, alpha: t.double()) : nil
    var recipe = MetalGlassRecipe(dark: dark, style: clear ? .clear : .regular, keyWindow: key, interacting: interacting, tint: tint, smoothness: t.double())
    recipe.subdued = subdued
    let canvas = t.doubles(2), scale = t.double(), pad = t.double()
    var frames: [(frame: [Double], cornerRadius: Double)] = []
    for _ in 0 ..< t.int() { frames.append((t.doubles(4), t.double())) }
    var scene = recipe.scene(name: "x", canvas: canvas, scale: scale, elements: frames, layerScale: 1)
    scene.renderOptions.targetGamma = 2.2
    return (scene, pad)
}

func outcome(_ result: GlassProgramDrawing.EncodeResult) -> String {
    switch result {
    case .empty: "empty"
    case .noProgram: "none"
    case .invalid: "invalid"
    case let .encoded(bytes): hex(bytes)
    }
}

func pathSteps(_ t: inout Tokens) -> [MetalGlassPathSDF.Step] {
    func point() -> [Double] { [t.double(), t.double()] }
    var steps: [MetalGlassPathSDF.Step] = []
    for _ in 0 ..< t.int() {
        switch t.word() {
        case "M": steps.append(.move(point()))
        case "L": steps.append(.line(point()))
        case "Q": steps.append(.quad(point(), point()))
        case "C": steps.append(.cubic(point(), point(), point()))
        default: steps.append(.close)
        }
    }
    return steps
}

func shifted(_ steps: [MetalGlassPathSDF.Step], _ canvas: [Double]) -> [MetalGlassPathSDF.Step] {
    func p(_ v: [Double]) -> [Double] { [v[0] - canvas[0], v[1] - canvas[1]] }
    return steps.map { step in
        switch step {
        case let .move(a): .move(p(a))
        case let .line(a): .line(p(a))
        case let .quad(a, b): .quad(p(a), p(b))
        case let .cubic(a, b, c): .cubic(p(a), p(b), p(c))
        case .close: .close
        }
    }
}

func pathGlass(_ t: inout Tokens) -> String {
    let dark = t.flag(), clear = t.flag(), key = t.flag(), subdued = t.flag(), interacting = t.flag()
    let tint: MetalGlassTint? = t.flag() ? MetalGlassRecipe.systemBlueTint(dark: dark, alpha: t.double()) : nil
    var recipe = MetalGlassRecipe(dark: dark, style: clear ? .clear : .regular, keyWindow: key, interacting: interacting, tint: tint, smoothness: t.double())
    recipe.subdued = subdued
    let canvas = t.doubles(2), scale = t.double(), pad = t.double(), spacing = t.double(), shapeDark = t.flag()
    var frames: [[Double]] = [], paths: [[MetalGlassPathSDF.Step]] = []
    for _ in 0 ..< t.int() {
        frames.append(t.doubles(4))
        paths.append(pathSteps(&t))
    }
    let x = frames.map { $0[0] }.min() ?? 0, y = frames.map { $0[1] }.min() ?? 0
    let union = [x, y, (frames.map { $0[0] + $0[2] }.max() ?? 0) - x, (frames.map { $0[1] + $0[3] }.max() ?? 0) - y]
    var scene = recipe.scene(name: "x", canvas: canvas, scale: scale, elements: frames.count > 1 ? [(union, 0)] : [(frames[0], 0)], layerScale: 1)
    scene.renderOptions.targetGamma = 2.2
    if frames.count > 1 { scene.tuneGroup(innerMinimum: frames.map { min($0[2], $0[3]) }.min() ?? 0) }
    guard let plan = MetalGlassPlan(scene: scene, pad: pad) else { return "noplan" }
    let boxes = frames.map { [$0[0] - plan.canvas[0], $0[1] - plan.canvas[1], $0[2], $0[3]] }
    let locals = paths.map { shifted($0, plan.canvas) }
    func outline(_ i: Int, _ rect: [Double]) -> GlassProgramOutline {
        GlassOutlineGeometry.outline(steps: locals[i], box: CGRect(glassBox: boxes[i]), rect: CGRect(glassBox: rect), origin: .zero, scale: scale)
    }
    let glass: GlassProgramGlass
    if frames.count == 1 {
        glass = GlassProgramGlass(plan: plan, shape: .path(outline(0, MetalGlassPathSDF.imageRect(box: boxes[0])), dark: shapeDark))
    } else {
        let layout = MetalGlassGroupLayout(boxes: boxes, spacing: spacing, dark: shapeDark)
        glass = GlassProgramGlass(plan: plan, shape: .group(boxes.indices.map { .path(outline($0, layout.rects[$0])) }, rect: layout.rect, smoothness: spacing, clamp: layout.clamp))
    }
    return outcome(GlassProgramDrawing.encodeResult(frame: .crop(plan), build: { $0.glass(glass) }))
}

func d(_ value: Double) -> String {
    let text = String(value.bitPattern, radix: 16)
    return String(repeating: "0", count: 16 - text.count) + text
}

func ds(_ values: [Double]) -> String { values.map(d).joined(separator: " ") }
func b(_ value: Bool) -> String { value ? "1" : "0" }

let sceneNames = (MetalGlassInputs.serverDefaults.keys.map { String($0) } + ["KeyFillHighlightSpreadSDR"]).sorted()
let fillKeys = ["BleedColorMatrixFillColor", "FaceColorMatrixFillColor", "ShadowColorMatrixFillColor"]

func dump(_ s: MetalGlassScene) -> String {
    var out: [String] = [ds(s.canvas), ds([s.scale, s.backdropScale, s.marginWidth, s.smoothness]), String(s.elements.count)]
    for e in s.elements { out.append(ds(e.frame + [e.cornerRadius, e.gradientOvalization, Double(e.stretch.width), Double(e.stretch.height)]) + " " + b(e.continuous)) }
    out.append(ds(sceneNames.map { s.inputs.num($0) }))
    for key in fillKeys { out.append(s.inputs.color(key).map { "1 " + ds($0) } ?? "0") }
    out.append(s.inputs.shadowOffset.map { "1 " + ds($0) } ?? "0")
    if let r = s.rim {
        out.append("1 " + ds([r.keyAngle, r.fillAngle, r.keySpread, r.fillSpread, r.keyHeight, r.fillHeight, r.keyAmount, r.fillAmount, r.curvature, r.diffuseAmountScale, r.diffuseHeightScale, r.diffuseSpreadScale] + r.keyColor + r.fillColor + [r.opacity] + r.matrix + [r.clamp]))
    } else { out.append("0") }
    if let t = s.tint { out.append("1 " + ds(t.matrix + [t.clamp, t.fillOffset] + t.distances + t.alphas + t.bezier)) } else { out.append("0") }
    if let f = s.foreground {
        out.append("1 " + ds([f.refractionAmount, f.refractionHeight, f.refractionOffset, f.refractionAngle, f.aberrationAmount, f.aberrationHeight, f.aberrationOffset, f.aberrationAngle, f.edgeStart, f.edgeEnd, f.edgeOpacityStart, f.edgeOpacityEnd]))
    } else { out.append("0") }
    let o = s.renderOptions
    out.append(ds([o.targetGamma, o.pyramidReach, o.pyramidExtraOutset, o.headroom, o.pyramidApronK]) + " " + b(o.pyramidCoversStretch) + b(o.pyramidYUp) + " " + String(o.pyramidEdgeMode) + " " + o.captureSnap + " " + o.pyramidCaptureFormat)
    out.append(s.shapeTransform.map { "1 " + ds($0) } ?? "0")
    out.append(ds(s.originPx))
    return out.joined(separator: " ")
}

func dumpDisplacement(_ x: GlassSegmentedPasses.Displacement?) -> String {
    guard let x else { return "nil" }
    return dump(x.scene) + " " + ds([Double(x.lens.minX), Double(x.lens.minY), Double(x.lens.width), Double(x.lens.height), x.height, Double(x.amount), Double(x.flex)]) + " " + b(x.inside)
}

func rectTokens(_ t: inout Tokens) -> CGRect { CGRect(x: t.double(), y: t.double(), width: t.double(), height: t.double()) }

func planSummary(_ p: MetalGlassPlan?) -> String {
    guard let p else { return "noplan" }
    return ds(p.canvas) + " " + [p.originPixels[0], p.originPixels[1], p.rootPixels[0], p.rootPixels[1], p.width, p.height].map(String.init).joined(separator: ",") + " " + dump(p.root) + " " + dump(p.scene)
}

func layoutTokens(_ t: inout Tokens) -> MetalGlassSegmentedLayout {
    let size = MetalGlassSegmentSize(name: String(t.word()))!, count = t.int()
    return MetalGlassSegmentedLayout(labels: (0 ..< count).map(String.init), advances: t.doubles(count), size: size)
}

func pressState(_ t: inout Tokens) -> MetalGlassPress.State {
    var s = MetalGlassPress.State(scale: t.double(), glowCenter: CGPoint(x: t.double(), y: t.double()), glowSize: t.double(), glowOpacity: 0, bigGlowOpacity: 0, active: false)
    s.glowBaseSize = t.double()
    s.glowLimit = t.double()
    s.glowIsWhite = t.flag()
    s.glowOpacity = t.double()
    s.bigGlowOpacity = t.double()
    s.active = t.flag()
    return s
}

func lensState(_ t: inout Tokens) -> MetalGlassSegmentedLens.State {
    let rect = rectTokens(&t), p = t.double(), lifted = t.flag(), selected = t.int(), platter = pressState(&t), animating = t.flag()
    var s = MetalGlassSegmentedLens.State(rect: rect, p: p, lifted: lifted, selected: selected, platter: platter, animating: animating)
    s.pillLayers = t.int()
    s.clonesGrouped = t.flag()
    s.lensScale = CGSize(width: t.double(), height: t.double())
    return s
}

func masks(_ t: inout Tokens) -> [GlassProgramMask?] {
    (0 ..< t.int()).map { _ in
        guard t.flag() else { return nil }
        let rect = rectTokens(&t), width = t.int(), height = t.int(), seed = t.int()
        return GlassProgramMask(coverage: (0 ..< width * height).map { UInt8(truncatingIfNeeded: seed + $0 * 37) }, width: width, height: height, rect: rect)
    }
}

func canvasSize(_ c: [Double]) -> CGSize { CGSize(width: c[0], height: c[1]) }

func segmentedMode(_ t: inout Tokens) -> String {
    let layout = layoutTokens(&t), state = lensState(&t), dark = t.flag(), key = t.flag(), origin = CGPoint(x: t.double(), y: t.double())
    let canvas = t.doubles(2), scale = t.double(), zoom = t.double(), gamma = t.double(), labels = masks(&t)
    let f = GlassProgramSegmented(layout: layout, state: state, dark: dark, key: key, origin: origin)
    guard let (plan, platter) = f.plan(canvas: canvas, scale: scale, zoom: zoom, gamma: gamma) else { return "noplan" }
    let passes = GlassSegmentedPasses(f, root: plan.root, labels: labels.map { $0?.rect })
    func pass(_ p: GlassSegmentedPasses.Pass) -> String {
        switch p {
        case let .displacement(x): "D " + dumpDisplacement(x)
        case let .vibrant(v, label): "V " + (label.map(String.init) ?? "-") + " " + ds(v.matrix + [v.clamp, v.opacity]) + " " + [v.shape, v.clip, v.knock].map { x in x.map { "1 " + ds([Double($0.0.minX), Double($0.0.minY), Double($0.0.width), Double($0.0.height), $0.1]) } ?? "0" }.joined(separator: " ") + " " + (v.mask.map { "1 " + ds([Double($0.minX), Double($0.minY), Double($0.width), Double($0.height)]) } ?? "0") + " " + b(v.offscreen8)
        }
    }
    let lens = passes.lens.map { "L " + dump($0.scene) + " " + ds([$0.foregroundAspect, $0.opacity]) } ?? "L nil"
    let bytes = outcome(GlassProgramDrawing.encodeResult(frame: .crop(plan), build: { $0.segmented(f, plan: plan, labels: labels) }))
    return [planSummary(plan), dump(platter), String(passes.platter.count), passes.platter.map(pass).joined(separator: "|"), String(passes.clones.count), passes.clones.map(pass).joined(separator: "|"), lens, bytes].joined(separator: " ; ")
}

func tabLens(_ t: inout Tokens) -> GlassTabLens {
    GlassTabLens(rect: rectTokens(&t), size: CGSize(width: t.double(), height: t.double()), optics: t.double(), progress: t.double())
}

func tabLensMode(_ t: inout Tokens) -> String {
    let lens = tabLens(&t), canvas = t.doubles(2), scale = t.double(), origin = [t.int(), t.int()], size = [t.int(), t.int()]
    let edges = lens.missedEdges(scale: scale, origin: origin, size: size).map { $0.map(String.init).joined(separator: ",") }.joined(separator: "/")
    return [lens.scene(canvas: canvas, scale: scale).map(dump) ?? "nil", dumpDisplacement(lens.backdrop(canvas: canvas, scale: scale)), lens.icons(canvas: canvas, scale: scale).map(dumpDisplacement).joined(separator: "|"),
            GlassTabLens.wholePixels(lens.rect, scale: scale).map(String.init).joined(separator: ","), edges, ds([lens.fullHeight, lens.iconOpacity, lens.magnification, lens.innerShadow.drop, lens.innerShadow.blur, lens.innerShadow.opacity])].joined(separator: " ; ")
}

func tabsMode(_ t: inout Tokens) -> String {
    let lens = tabLens(&t), dark = t.flag(), canvas = t.doubles(2), scale = t.double(), bar = rectTokens(&t), gamma = t.double(), bend = t.int(), opacity = t.double()
    let colorCount = t.int(), color = t.doubles(colorCount), amount = t.double()
    let f = GlassProgramTabs(tabs: lens, dark: dark, canvas: canvas, scale: scale)
    guard let plan = f.plan(bar: bar, gamma: gamma) else { return "noplan" }
    func run(_ build: @escaping (GlassProgramBuilder) -> Bool) -> String { outcome(GlassProgramDrawing.encodeResult(frame: .crop(plan), build: build)) }
    let ink = GlassTabInk.blend(GlassTabInk.selected(color, dark: dark), from: color, by: amount)
    return [planSummary(plan), run { $0.tabHighlight(f, opacity: opacity, gamma: gamma) }, run { $0.tabBackdrop(f, plan: plan) }, run { $0.tabGlass(f, plan: plan) },
            run { $0.tabInk(ink, over: bar, press: nil, canvas: canvasSize(canvas), scale: scale, gamma: gamma) }, run { $0.tabContent(f, bend: bend, plan: plan) }, run { $0.tabEdge(f, plan: plan) }].joined(separator: " ; ")
}

func lensMode(_ t: inout Tokens) -> String {
    let rect = rectTokens(&t), canvas = t.doubles(2), scale = t.double(), progress = t.double(), dark = t.flag(), pill = t.flag(), follows = t.flag(), parts = GlassProgramParts(rawValue: t.int())
    guard let plan = GlassProgramBuilder.lensPlan(rect: rect, canvas: canvas, scale: scale) else { return "noplan" }
    return planSummary(plan) + " ; " + outcome(GlassProgramDrawing.encodeResult(frame: .crop(plan), build: { $0.lens(rect: rect, canvas: canvas, scale: scale, progress: progress, dark: dark, drawsPill: pill, followsTabs: follows, parts: parts, plan: plan) }))
}

func scenesMode(_ t: inout Tokens) -> String {
    let index = t.int(), frame = rectTokens(&t), canvas = t.doubles(2), scale = t.double()
    let names = MetalGlassControlScenes.names + ["missing"]
    let found = MetalGlassControlScenes.scene(names[index % names.count]).map(dump) ?? "nil"
    return found + " ; " + (MetalGlassControlScenes.lens(frame: frame, canvas: canvas, scale: scale).map(dump) ?? "nil") + " ; "
        + ([true, false].flatMap { dark in [MetalGlassSegmentSize.large, .regular, .extraLarge].flatMap { size in [true, false].map { key in MetalGlassControlScenes.platter(size, dark: dark, key: key).map(dump) ?? "nil" } } }.joined(separator: "|"))
}

while let line = readLine() {
    var t = Tokens(line)
    switch t.word() {
    case "g":
        let (scene, pad) = scene(&t)
        let opacity = t.optionalDouble(), parts = GlassProgramParts(rawValue: t.int()), window = t.flag()
        guard let plan = MetalGlassPlan(scene: scene, pad: pad) else { print("noplan"); continue }
        var glass = GlassProgramGlass(plan: plan, opacity: opacity, parts: parts)
        glass.foregroundAspect = t.optionalDouble()
        let frame = window ? GlassProgramFrame.window([plan.rootPixels[0], plan.rootPixels[1]]) : .crop(plan)
        print(outcome(GlassProgramDrawing.encodeResult(frame: frame, build: { $0.glass(glass) })))
    case "p": print(pathGlass(&t))
    case "sg": print(segmentedMode(&t))
    case "tl": print(tabLensMode(&t))
    case "tb": print(tabsMode(&t))
    case "ln": print(lensMode(&t))
    case "cs": print(scenesMode(&t))
    case "t":
        let count = t.int()
        _ = t.word()
        let (scene, pad) = scene(&t)
        _ = (t.optionalDouble(), t.int(), t.flag())
        guard let plan = MetalGlassPlan(scene: scene, pad: pad) else { print("noplan"); continue }
        let glass = GlassProgramGlass(plan: plan)
        var size = 0
        let start = DispatchTime.now().uptimeNanoseconds
        for _ in 0 ..< count {
            if case let .encoded(bytes) = GlassProgramDrawing.encodeResult(frame: .crop(plan), build: { $0.glass(glass) }) { size = bytes.count }
        }
        print("\((DispatchTime.now().uptimeNanoseconds - start) / UInt64(count)) ns per program, \(size) bytes")
    default: fatalError("mode")
    }
}

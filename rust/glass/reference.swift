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

func floats(_ values: [Float]) -> String { values.map(f).joined(separator: " ") }

func number(_ word: Substring) -> Double? { word == "-" ? nil : Double(bitPattern: UInt64(word, radix: 16)!) }

func show<T>(_ value: T?, _ text: (T) -> String) -> String { value.map(text) ?? "-" }

struct Tokens {
    var words: [Substring]
    var index = 0

    init(_ line: String) { words = line.split(separator: " ", omittingEmptySubsequences: true) }

    var isDone: Bool { index >= words.count }

    mutating func word() -> Substring {
        defer { index += 1 }
        return words[index]
    }

    mutating func double() -> Double { number(word())! }
    mutating func optionalDouble() -> Double? { number(word()) }
    mutating func optionalInt() -> Int? {
        let w = word()
        return w == "-" ? nil : Int(w)!
    }
    mutating func rest() -> [Substring] {
        defer { index = words.count }
        return Array(words[index...])
    }
}

func waveSpec(_ t: inout Tokens) -> LoomGlassWaveSpec {
    var r: [String: Value] = [:]
    for key in ["rest", "max"] { if let v = t.optionalDouble() { r[key] = .double(v) } }
    if let v = t.optionalDouble() { r["crests"] = .double(v) }
    for key in ["amplitude", "travel"] { if let v = t.optionalDouble() { r[key] = .double(v) } }
    let flat = t.word()
    if flat != "-" { r["flat"] = .bool(flat == "1") }
    let animated = t.word()
    if animated == "n" { r["animated"] = .null } else if animated != "-" { r["animated"] = .bool(animated == "1") }
    if let v = t.optionalInt() { r["seed"] = .int(v) }
    if let v = t.optionalDouble() { r["disc"] = .double(v) }
    return LoomGlassWaveSpec(.record(r))
}

func describe(_ spec: LoomGlassWaveSpec, _ width: Double) -> String {
    [d(Double(spec.rest)), d(Double(spec.maxLevel)), String(spec.crests), d(Double(spec.amplitude)), d(Double(spec.travel)), spec.flat ? "1" : "0",
     spec.animated ? "1" : "0", show(spec.seed) { String($0) }, show(spec.disc) { d(Double($0)) }, d(Double(spec.overflow)), d(Double(spec.height)),
     d(Double(spec.edgeInset(width: CGFloat(width))))].joined(separator: " ")
}

func wave(_ t: inout Tokens) -> String {
    switch t.word() {
    case "z":
        var random = LoomGlassWaveRandom(seed: t.optionalInt())
        let count = Int(t.word())!
        return (0 ..< count).map { _ in d(random.next()) }.joined(separator: " ")
    case "s":
        let spec = waveSpec(&t)
        return describe(spec, t.double())
    case "m":
        let spec = waveSpec(&t), width = t.double()
        var model = LoomGlassWaveModel(crests: spec.crests, seed: spec.seed)
        for op in t.rest() {
            let value = CGFloat(Double(bitPattern: UInt64(op.dropFirst(), radix: 16)!))
            if op.first == "L" { model.setLevel(value) } else { model.advance(by: value) }
        }
        return "\(d(Double(model.target))) \(d(Double(model.level))) \(floats(model.parameters(width: CGFloat(width), spec: spec)))"
    case "d":
        let spec = waveSpec(&t), side = t.double()
        var disc = LoomGlassDiscModel(seed: spec.seed)
        for op in t.rest() {
            if op.first == "S" { disc.setActive(op.dropFirst() == "1"); continue }
            let value = CGFloat(Double(bitPattern: UInt64(op.dropFirst(), radix: 16)!))
            if op.first == "L" { disc.setLevel(value) } else { disc.advance(by: value) }
        }
        return [d(Double(disc.target)), d(Double(disc.level)), d(Double(disc.presence)), disc.active ? "1" : "0", disc.settled ? "1" : "0",
                d(Double(LoomGlassDiscModel.side(disc: CGFloat(side)))), floats(disc.parameters(disc: CGFloat(side), flat: spec.flat))].joined(separator: " ")
    case "h":
        var shapes = LoomGlassWaveShapes(), spec = LoomGlassWaveSpec()
        let width = t.double()
        var steps: [String] = []
        while !t.isDone {
            switch t.word() {
            case "C":
                let next = waveSpec(&t)
                steps.append(shapes.configure(next, after: spec) ? "1" : "0")
                spec = next
            case "H": steps.append(shapes.hears(t.double()) ? "1" : "0")
            case "L": shapes.setLevel(t.double(), of: spec)
            default: shapes.advance(by: t.double())
            }
        }
        return "\(steps.joined(separator: ",")) \(show(shapes.parameters(width: CGFloat(width), spec: spec)) { floats($0) })"
    case "r":
        let seconds = t.double()
        let flat = t.word() == "1", reduces = t.word() == "1", settled = t.word(), animated = t.word() == "1", active = t.word() == "1"
        let animates = LoomGlassWaveRuntimePlan.shouldAnimateWave(isFlat: flat, reducesMotion: reduces, discSettled: settled == "-" ? nil : settled == "1", specAnimated: animated, appActive: active)
        return "\(d(LoomGlassWaveRuntimePlan.step(seconds))) \(d(LoomGlassWaveRuntimePlan.colorProgress(elapsed: seconds))) \(animates ? 1 : 0)"
    default:
        var colors = LoomGlassWaveColors<Int, Double>()
        var seen: [String] = []
        let words = t.rest()
        var i = 0
        func list(_ word: Substring) -> [Substring] { word.split(separator: ",").filter { $0 != "." } }
        while i < words.count {
            switch words[i] {
            case "P":
                let palette = list(words[i + 2]).map { Int($0)! }
                seen.append(colors.change(to: palette, fades: words[i + 1] == "1") ? "1" : "0")
                i += 3
            case "A":
                colors.advance(by: Double(bitPattern: UInt64(words[i + 1], radix: 16)!))
                i += 2
            default:
                colors.show(list(words[i + 1]).map { Double(bitPattern: UInt64($0, radix: 16)!) }) { from, to, mix in from + (to - from) * mix }
                seen.append(colors.shown.map(d).joined(separator: ","))
                i += 2
            }
            seen.append(colors.isFading ? "1" : "0")
        }
        return seen.joined(separator: " ")
    }
}

func rect4(_ t: inout Tokens) -> CGRect {
    CGRect(x: t.double(), y: t.double(), width: t.double(), height: t.double())
}

func rectWords(_ r: CGRect) -> String { [d(Double(r.origin.x)), d(Double(r.origin.y)), d(Double(r.size.width)), d(Double(r.size.height))].joined(separator: " ") }

func vector(_ words: [Substring]) -> (VectorContent, VectorNode) {
    var content = VectorContent(), node = VectorNode()
    var i = 0
    while i < words.count {
        let verb: VectorVerb
        switch words[i] {
        case "M": verb = .move
        case "L": verb = .line
        case "Q": verb = .quad
        case "C": verb = .cubic
        default: verb = .close
        }
        content.verbs.append(verb.rawValue)
        for k in 0 ..< verb.pointCount * 2 { content.points.append(Float(bitPattern: UInt32(words[i + 1 + k], radix: 16)!)) }
        i += 1 + verb.pointCount * 2
    }
    node.verbCount = Int32(content.verbs.count)
    content.nodes.append(node)
    return (content, node)
}

func pathSteps(_ words: [Substring]) -> [MetalGlassPathSDF.Step] {
    func point(_ i: Int) -> [Double] { [Double(bitPattern: UInt64(words[i], radix: 16)!), Double(bitPattern: UInt64(words[i + 1], radix: 16)!)] }
    var steps: [MetalGlassPathSDF.Step] = []
    var i = 0
    while i < words.count {
        switch words[i] {
        case "M": steps.append(.move(point(i + 1))); i += 3
        case "L": steps.append(.line(point(i + 1))); i += 3
        case "Q": steps.append(.quad(point(i + 1), point(i + 3))); i += 5
        case "C": steps.append(.cubic(point(i + 1), point(i + 3), point(i + 5))); i += 7
        default: steps.append(.close); i += 1
        }
    }
    return steps
}

func stepWords(_ steps: [MetalGlassPathSDF.Step]) -> String {
    func p(_ v: [Double]) -> String { "\(d(v[0])) \(d(v[1]))" }
    return steps.map { step in
        switch step {
        case let .move(a): "M \(p(a))"
        case let .line(a): "L \(p(a))"
        case let .quad(a, b): "Q \(p(a)) \(p(b))"
        case let .cubic(a, b, c): "C \(p(a)) \(p(b)) \(p(c))"
        case .close: "Z"
        }
    }.joined(separator: " ")
}

func coverageWords(_ bytes: [UInt8]?) -> String {
    bytes.map { $0.map { String(format: "%02x", $0) }.joined() } ?? "-"
}

func outline(_ t: inout Tokens) -> String {
    switch t.word() {
    case "b":
        let (content, node) = vector(t.rest())
        return show(GlassOutlineGeometry.bounds(content, node)) { rectWords($0) }
    case "f":
        let rect = rect4(&t)
        let words = t.rest()
        let cut = words.firstIndex(of: "/") ?? words.count
        let (content, node) = vector(Array(words[..<cut]))
        let frame: (VectorContent, VectorNode)? = cut < words.count && words[cut + 1] != "-" ? vector(Array(words[(cut + 1)...])) : nil
        guard let fitted = GlassOutlineGeometry.fit(content, node, into: rect, frame: frame) else { return "-" }
        return "\(stepWords(fitted.steps)) / \(rectWords(fitted.box))"
    case "c":
        let w = Int(t.word())!, h = Int(t.word())!
        let rect = rect4(&t), scale = t.double()
        let origin = CGPoint(x: t.double(), y: t.double()), box = rect4(&t)
        let made = GlassOutlineGeometry.outline(steps: pathSteps(t.rest()), box: box, rect: rect, origin: origin, scale: scale)
        return "\(stepWords(made.steps)) / \(made.box.map(d).joined(separator: " ")) / \(made.rect.map(d).joined(separator: " ")) / \(coverageWords(made.coverage?(w, h)))"
    default:
        let w = Int(t.word())!, h = Int(t.word())!
        let rect = rect4(&t), scale = t.double()
        var rings: [[(x: Double, y: Double)]] = []
        while !t.isDone {
            let n = Int(t.word())!
            rings.append((0 ..< n).map { _ in (t.double(), t.double()) })
        }
        return coverageWords(GlassOutlineGeometry.coverage(rings, rect: rect, scale: scale, width: w, height: h))
    }
}

while let line = readLine() {
    var t = Tokens(line)
    switch t.word() {
    case "w": print(wave(&t))
    case "o": print(outline(&t))
    default: fatalError("mode")
    }
}

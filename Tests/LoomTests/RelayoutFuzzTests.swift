import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class RelayoutFuzzTests: XCTestCase {
    final class Measurer: TextMeasurer {
        var calls = 0
        var lineBreakQueries = 0
        var measuredText: ((String) -> Void)?
        /// The width each text was last laid out at, like the text box LoomUI keeps on the element.
        var laidOut: [ObjectIdentifier: CGFloat] = [:]

        func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize {
            calls += 1
            measuredText?(element.style.text)
            laidOut[ObjectIdentifier(element)] = maxWidth
            return Measurer.measure(element, maxWidth)
        }

        func textBrokeLines(_ element: Element) -> Bool? {
            lineBreakQueries += 1
            guard let width = laidOut[ObjectIdentifier(element)] else { return nil }
            return Measurer.measure(element, .infinity).width > width
        }

        static func measure(_ element: Element, _ maxWidth: CGFloat) -> CGSize {
            let size = element.effectiveFont.size ?? 13
            let advance = (size / 2).rounded(.up)
            let limit = element.storedStyle.lineLimit
            var lines: CGFloat = 1, line: CGFloat = 0, widest: CGFloat = 0
            for word in element.style.text.split(separator: " ") {
                let w = CGFloat(word.count) * advance
                if line == 0 {
                    line = w
                } else if line + advance + w <= maxWidth {
                    line += advance + w
                } else {
                    widest = max(widest, line)
                    if limit > 0, Int(lines) >= limit { line = 0; break }
                    lines += 1
                    line = w
                }
            }
            widest = max(widest, line)
            return CGSize(width: min(widest, maxWidth).rounded(.up), height: lines * (size + 4))
        }

        func imageSize(_ element: Element) -> CGSize { CGSize(width: 20, height: 20) }

        func firstBaseline(_ element: Element) -> CGFloat? {
            element.kind == .text ? (element.effectiveFont.size ?? 13) + 1 : nil
        }
    }

    struct Generator {
        var state: UInt64

        mutating func next(_ upperBound: Int) -> Int {
            state = state &* 6364136223846793005 &+ 1442695040888963407
            return Int((state >> 33) % UInt64(upperBound))
        }

        mutating func pick<T>(_ list: [T]) -> T { list[next(list.count)] }
    }

    static let words = ["", "a", "go", "short", "two words", "a few more words here", "one two three four five six seven eight nine ten", "longwordwithoutanyspaces", "mixed length words that wrap at narrow widths"]
    static let numbers: [Value] = [.null, .int(0), .int(4), .int(10), .double(37.5), .int(80), .int(150), .int(300)]
    static let strings = 5, numberSlots = 6, bools = 4, counts = 2

    final class FNode {
        enum Form { case leaf, block, branch }
        var form: Form
        var head: String
        var mods: [String]
        var kids: [FNode]
        var elseKids: [FNode]

        init(_ form: Form, _ head: String, mods: [String] = [], kids: [FNode] = [], elseKids: [FNode] = []) {
            self.form = form
            self.head = head
            self.mods = mods
            self.kids = kids
            self.elseKids = elseKids
        }

        var rendered: String {
            switch form {
            case .leaf: return head + mods.joined()
            case .block: return head + " {\n" + kids.map(\.rendered).joined(separator: "\n") + "\n}" + mods.joined()
            case .branch: return head + " {\n" + kids.map(\.rendered).joined(separator: "\n") + "\n} else {\n" + elseKids.map(\.rendered).joined(separator: "\n") + "\n}"
            }
        }
    }

    struct Source {
        var gen: Generator
        var wide = false
        var nodes = 0

        mutating func number() -> String {
            gen.next(3) == 0 ? "\(gen.pick([0, 4, 8, 12, 30, 60, 120]))" : "n\(gen.next(RelayoutFuzzTests.numberSlots))"
        }

        mutating func flag() -> String { "b\(gen.next(RelayoutFuzzTests.bools))" }

        mutating func modifiers(_ kind: String) -> [String] {
            var out: [String] = []
            var used = Set<Int>()
            for _ in 0..<gen.next(4) {
                let roll = gen.next(wide ? 30 : 17)
                let category = [0: 0, 1: 0, 12: 0, 2: 2, 14: 2, 4: 4, 13: 4][roll] ?? roll
                guard used.insert(category).inserted else { continue }
                switch roll {
                case 0: out.append(".padding(\(number()))")
                case 1: out.append(".padding(h: \(number()), v: \(number()))")
                case 2: out.append(".frame(width: \(number()))")
                case 3: out.append(".frame(height: \(number()))")
                case 4: out.append(".frame(maxWidth: \(flag()) ? .infinity : \(number()))")
                case 5: out.append(".frame(maxHeight: \(flag()) ? .infinity : \(number()))")
                case 6: out.append(".frame(minWidth: \(number()))")
                case 7: out.append(".font(size: \(flag()) ? 18 : 12)")
                case 8: out.append(".grow(\(flag()) ? 1 : 0)")
                case 9: out.append(".priority(\(number()))")
                case 10: out.append(".hidden(\(flag()))")
                case 11: out.append(".alignSelf(\(gen.pick([".leading", ".trailing", ".center", ".topLeading"])))")
                case 12: out.append(kind == "Text" ? ".lineLimit(\(gen.pick(["0", "1", "2"])))" : ".padding(2)")
                case 13: out.append(".frame(maxWidth: .infinity)")
                case 14: out.append(".frame(width: \(flag()) ? \"50%\" : \(number()))")
                case 15: out.append(".margin(\(number()))")
                case 17: out.append(".frame(minHeight: \(number()))")
                case 18: out.append(".aspect(\(flag()) ? 1 : 2.5)")
                case 19: out.append(".frame(height: \(flag()) ? \"50%\" : \(number()))")
                case 20: out.append(".margin(top: \(number()), leading: -4)")
                case 21: out.append(".alignsOverflow(\(flag()))")
                case 22: out.append(".justify(\(flag()) ? \"\(gen.pick(["center", "end"]))\" : \"\(gen.pick(["spaceBetween", "start"]))\")")
                case 23: out.append(".pixelCenter(\(gen.pick(["", "\"round\"", "\"shares\""])))")
                case 24: out.append(".ceilShares()")
                case 25: out.append(".grow(\(number()))")
                case 26: out.append(".spacing(\(number()))")
                case 27: out.append(".pixelSnap(false)")
                case 28: out.append(".frame(maxWidth: \(number()))")
                case 29: out.append(".fillHeight()")
                default: out.append(".background(\(flag()) ? .red : .blue)")
                }
            }
            return out
        }

        mutating func textValue() -> String {
            switch gen.next(4) {
            case 0: return "\"\(gen.pick(RelayoutFuzzTests.words))\""
            case 1: return "\"\\(s\(gen.next(RelayoutFuzzTests.strings))) end\""
            default: return "s\(gen.next(RelayoutFuzzTests.strings))"
            }
        }

        mutating func leaf() -> FNode {
            nodes += 1
            switch gen.next(wide ? 14 : 9) {
            case 9: return FNode(.leaf, "Toggle(isOn: $b0)", mods: modifiers("Toggle"))
            case 10: return FNode(.leaf, "Image(\"icon\")", mods: modifiers("Image"))
            case 11: return FNode(.leaf, "Progress(0.5)", mods: modifiers("ProgressView"))
            case 0: return FNode(.leaf, "Spacer()", mods: gen.next(3) == 0 ? [".frame(height: \(number()))"] : [])
            case 1: return FNode(.leaf, "Circle()", mods: modifiers("Circle"))
            case 2: return FNode(.leaf, "Divider()")
            case 3: return FNode(.leaf, "Rect()", mods: modifiers("Rect"))
            default:
                let head = "Text(\(textValue()))"
                return FNode(.leaf, head, mods: modifiers("Text"))
            }
        }

        mutating func children(_ depth: Int) -> [FNode] {
            var out: [FNode] = []
            for _ in 0..<(1 + gen.next(4)) { out.append(node(depth + 1)) }
            return out
        }

        mutating func node(_ depth: Int) -> FNode {
            guard depth < 6, nodes < 70, gen.next(10) >= 3 else { return leaf() }
            nodes += 1
            let spacing = gen.next(2) == 0 ? "" : "spacing: \(number())"
            switch gen.next(wide ? 19 : 12) {
            case 12, 13:
                let columns = gen.pick(["1", "2", "3", "c0 + 1", "b1 ? 2 : 3"])
                return FNode(.block, "Grid(\(columns)\(spacing.isEmpty ? "" : ", " + spacing))", mods: modifiers("Grid"), kids: children(depth))
            case 14, 15:
                return FNode(.block, "Wrap(\(spacing))", mods: modifiers("Wrap"), kids: children(depth))
            case 16:
                return FNode(.block, "Group", mods: [], kids: children(depth))
            case 17:
                guard depth < 3 else { return leaf() }
                return FNode(.block, "ScrollView(.horizontal)", mods: modifiers("ScrollView"), kids: [node(depth + 1)])
            case 18:
                return FNode(.block, "Button", mods: modifiers("Button"), kids: children(depth))
            case 0, 1, 2:
                let align = gen.pick(["", "align: .leading", "align: .trailing"])
                let args = [spacing, align].filter { !$0.isEmpty }.joined(separator: ", ")
                let kids = children(depth)
                return FNode(.block, "VStack(\(args))", mods: modifiers("VStack"), kids: kids)
            case 3, 4, 5:
                let align = wide && gen.next(3) > 0 ? "align: .firstBaseline" : gen.pick(["", "", "align: .firstBaseline", "align: .top", "align: .bottom"])
                let args = [spacing, align].filter { !$0.isEmpty }.joined(separator: ", ")
                let kids = children(depth)
                return FNode(.block, "HStack(\(args))", mods: modifiers("HStack"), kids: kids)
            case 6, 7:
                let head = "ZStack(\(gen.pick(["", "align: .topLeading", "align: .bottomTrailing"])))"
                let kids = children(depth)
                return FNode(.block, head, mods: modifiers("ZStack"), kids: kids)
            case 8:
                let kids = children(depth)
                return FNode(.block, "ViewThatFits", mods: modifiers("ViewThatFits"), kids: kids)
            case 9:
                let head = "if \(flag())"
                let kids = children(depth)
                return FNode(.branch, head, kids: kids, elseKids: children(depth))
            case 10:
                let head = "for i in range(c\(gen.next(RelayoutFuzzTests.counts)))"
                return FNode(.block, head, kids: children(depth))
            default:
                guard depth < 3 else { return leaf() }
                let kid = node(depth + 1)
                return FNode(.block, "ScrollView", mods: modifiers("ScrollView"), kids: [kid])
            }
        }
    }

    static func tree(seed: UInt64, wide: Bool = false) -> FNode {
        var s = Source(gen: Generator(state: 0x00f0_22e5_7a11_0000 &+ seed &* 0x9e37_79b9_7f4a_7c15), wide: wide)
        return FNode(.block, "VStack", kids: [s.node(0)])
    }

    static func source(_ tree: FNode) -> String {
        var head = ""
        for i in 0..<strings { head += "state s\(i) = \"\(words[(i * 3 + 1) % words.count])\"\n" }
        for i in 0..<numberSlots { head += "state n\(i) = \([4, 10, 37.5, 80, 150, 0][i])\n" }
        for i in 0..<bools { head += "state b\(i) = \(i % 2 == 0 ? "false" : "true")\n" }
        for i in 0..<counts { head += "state c\(i) = \(i + 1)\n" }
        return head + tree.rendered + "\n"
    }

    static func names() -> [String] {
        (0..<strings).map { "s\($0)" } + (0..<numberSlots).map { "n\($0)" } + (0..<bools).map { "b\($0)" } + (0..<counts).map { "c\($0)" }
    }

    static func randomValue(_ name: String, _ gen: inout Generator) -> Value {
        switch name.first {
        case "s": return .string(gen.pick(words))
        case "n": return gen.pick(numbers)
        case "b": return .bool(gen.next(2) == 0)
        default: return .int(gen.next(4))
        }
    }

    struct Shot: Equatable {
        var frames: [CGRect] = []
        var content: [CGSize] = []
        var choices: [Int] = []
        /// Visible texts whose last layout doesn't break lines as their frame does: a renderer would draw a stale box.
        var stale: [Int] = []
    }

    static func shot(_ e: Element, _ out: inout Shot, _ measurer: Measurer? = nil) {
        if e.storedStyle.hidden {
            out.frames.append(.null)
            return
        }
        if measurer != nil, e.kind == .text, e.frame.width > 0, !e.textMeasureWidth.isNaN {
            let w = CGFloat(e.textMeasureWidth)
            let inner = max(0, e.frame.width - e.storedStyle.padding.horizontal)
            if Measurer.measure(e, w) != Measurer.measure(e, inner) { out.stale.append(out.frames.count) }
        }
        out.frames.append(e.frame)
        if e.kind == .scroll || e.kind == .hscroll { out.content.append(e.contentSize) }
        if e.kind == .fits { out.choices.append(e.fitsChoice) }
        for c in e.children { shot(c, &out, measurer) }
    }

    static func fresh(_ document: Document, _ state: [String: Value], _ size: CGSize) -> Shot {
        let runtime = LoomRustSession(document: document, initialState: state)
        LoomHostLayout(measurer: Measurer()).placePage(runtime, in: size)
        var out = Shot()
        shot(runtime.root, &out)
        return out
    }

    func testOnlyEligibleTextConsultsTheLineBreakReport() throws {
        for modifier in ["", ".frame(width: 200)", ".frame(maxWidth: 200)", ".frame(maxWidth: .infinity)",
                         ".frame(width: \"50%\")", ".margin(4)"] {
            let document = try LoomCompiler.compile("Text(\"short\")" + modifier)
            let runtime = LoomRustSession(document: document)
            let measurer = Measurer()
            let engine = LoomHostLayout(measurer: measurer)
            let proposal = CGSize(width: 400, height: 500)
            _ = engine.measurePage(runtime, proposal)
            _ = engine.measurePage(runtime, proposal)
            XCTAssertEqual(measurer.calls, 1, modifier)
            XCTAssertEqual(measurer.lineBreakQueries, modifier.isEmpty ? 1 : 0, modifier)
            XCTAssertEqual(runtime.root.widthRange, modifier.isEmpty ? .narrower : .exact, modifier)
        }
    }
}

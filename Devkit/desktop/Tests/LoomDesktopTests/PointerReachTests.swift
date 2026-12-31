@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class PointerReachTests: ScreenTestCase {
    private struct Random {
        var state: UInt64

        mutating func next(_ limit: Int) -> Int {
            state = state &* 6364136223846793005 &+ 1442695040888963407
            return Int((state >> 33) % UInt64(limit))
        }

        mutating func pick<T>(_ list: [T]) -> T { list[next(list.count)] }

        mutating func number() -> String { next(3) == 0 ? "\(pick([-40, 4, 12, 30, 70, 110]))" : "n\(next(5))" }
        mutating func flag() -> String { "b\(next(4))" }

        mutating func modifiers() -> String {
            var out = ""
            for _ in 0..<next(4) {
                switch next(20) {
                case 0, 1: out += ".offset(x: \(number()), y: \(number()))"
                case 2: out += ".scale(\(flag()) ? 1.6 : \(pick(["0.4", "1", "0"])))"
                case 3: out += ".rotation(\(number()))"
                case 4: out += ".scale(x: \(flag()) ? -1 : 1, y: 1)"
                case 5: out += ".clip()"
                case 6: out += ".zIndex(\(flag()) ? 1 : 0)"
                case 7: out += ".hidden(\(flag()))"
                case 8: out += ".flipsForRightToLeft()"
                case 9: out += ".layoutDirection(\(flag()) ? .rightToLeft : .leftToRight)"
                case 10: out += ".rotation3D(\(flag()) ? 50 : 180)\(pick(["", ".backface(false)"]))"
                case 11: out += ".anchor(.topLeading)"
                case 12: out += ".padding(\(pick([2, 6, 15])))"
                case 13: out += ".margin(top: \(number()), leading: -12)"
                case 14: out += ".frame(width: \(pick([20, 60, 120])))"
                case 15: out += ".frame(height: \(pick([10, 40, 90])))"
                case 16: out += ".blend(\"\(pick(["multiply", "destinationOut"]))\")"
                case 17: out += ".transform(matrix: \(flag()) ? [1, 0.4, -0.7, 1.2, \(number()), 0] : \(pick(["[]", "[0.8, 0, 0, -0.004, 0, 1, 0, 0, 0, 0, 1, 0, 0, 30, 0, 1]", "[0, 0, 0, 1, 0, 0]"])))"
                case 18: out += ".rowPin(id: \"\(state)\", from: \(next(9)), line: \(pick([0, 40, 120])))"
                default: out += ".onTap {}"
                }
            }
            return out
        }

        mutating func views(_ depth: Int) -> String { (0...next(3)).map { _ in view(depth) }.joined(separator: "\n") }

        mutating func view(_ depth: Int) -> String {
            guard depth > 0, next(5) > 0 else { return "Rect().frame(width: \(pick([10, 25, 50])), height: \(pick([8, 20, 45])))" + modifiers() }
            let inside = views(depth - 1)
            switch next(12) {
            case 0, 1: return "VStack(spacing: \(pick([-6, 0, 5]))) {\n\(inside)\n}" + modifiers()
            case 2, 3: return "HStack(spacing: \(pick([-6, 0, 5]))) {\n\(inside)\n}" + modifiers()
            case 4, 5: return "ZStack(alignment: .topLeading) {\n\(inside)\n}" + modifiers()
            case 6: return "if \(flag()) {\n\(inside)\n} else {\n\(view(depth - 1))\n}"
            case 7: return "for i in range(c\(next(2))) key i {\n\(inside)\n}"
            case 8: return "ViewThatFits {\n\(inside)\n}" + modifiers()
            case 9: return "ScrollView { VStack {\n\(inside)\n\(inside)\n} }.frame(width: 90, height: 60)" + modifiers()
            case 10: return """
                ScrollView { List(spacing: 0) { for i in range(c\(next(2)) * 8) key i {
                    ZStack(alignment: .topLeading) {\n\(inside)\n}.frame(height: 24).sticky(i % 5 == 0)
                } } }.frame(width: 100, height: 80)
                """ + modifiers()
            default: return "ZStack {\nRect().frame(width: 60, height: 40)\nZStack {\n\(inside)\n}.frame(width: 60, height: 40)\n}.frame(width: 60, height: 40).cube([\"progress\": \(flag()) ? 0.3 : 0.8, \"direction\": \"right\"])"
            }
        }
    }

    override var size: CGSize { CGSize(width: 260, height: 220) }

    private func everything(_ screen: Screen) -> [Element] {
        var all = [screen.runtime.root!]
        screen.runtime.root.forEachDescendant { all.append($0) }
        return all
    }

    private func found(_ screen: Screen, _ p: CGPoint) -> [Element] {
        var found: [Element] = []
        _ = screen.hit(p) { found.append($0); return false }
        return found
    }

    private func check(_ screen: Screen, _ points: [CGPoint], _ message: @autoclosure () -> String = "", line: UInt = #line) -> Int {
        let first = points.map { found(screen, $0) }, second = points.map { found(screen, $0) }
        for (i, p) in points.enumerated() where !first[i].elementsEqual(second[i], by: ===) {
            XCTFail("\(p): \(first[i].map(\.kind)), then \(second[i].map(\.kind))\n\(message())", line: line)
            break
        }
        return second.reduce(0) { $0 + $1.count }
    }

    func testRandomChangingLayoutsFindTheSameViewsTwice() throws {
        let first = ProcessInfo.processInfo.environment["REACH_FIRST"].flatMap(UInt64.init) ?? 1
        let seeds = ProcessInfo.processInfo.environment["REACH_SEEDS"].flatMap(UInt64.init) ?? 60
        var hits = 0
        for seed in first..<first + seeds {
            var random = Random(state: seed &* 0x9E37_79B9_7F4A_7C15)
            let state = (0..<5).map { "state n\($0) = \([-30, 0, 8, 25, 60][$0])" } + (0..<4).map { "state b\($0) = \($0 % 2 == 0)" } + ["state c0 = 2", "state c1 = 3"]
            let source = state.joined(separator: "\n") + "\nZStack(alignment: .topLeading) {\n\(random.views(4))\n}.frame(width: 260, height: 220)"
            let screen = try open(source, rightToLeft: random.next(3) == 0)
            let list = try open("ScrollView { List(spacing: 0) { for i in range(20) key i { Rect().frame(width: 200, height: 30) } } }.frame(width: 260, height: 220)")
            for step in 1...14 {
                for _ in 0...random.next(2) {
                    switch random.next(4) {
                    case 0: screen.runtime.set("n\(random.next(5))", .int(random.pick([-60, -15, 0, 10, 45, 90, 150])))
                    case 1: screen.runtime.set("b\(random.next(4))", .bool(random.next(2) == 0))
                    case 2: screen.runtime.set("c\(random.next(2))", .int(random.next(5)))
                    default:
                        let scrolls = (everything(screen) + [list.runtime.root]).filter { $0.kind.isScroll && $0.maxScrollOffset > 0 }
                        if !scrolls.isEmpty { random.pick(scrolls).scrollOffset.y = CGFloat(random.next(80)) }
                    }
                }
                if step % 5 == 1 { screen.pinRows(to: random.next(4) > 0 ? list : nil) }
                screen.frame(size, scale: 1, time: Double(step) * 0.02)
                let points = (0..<random.pick([1, 4, 25])).map { _ in CGPoint(x: random.next(300) - 20, y: random.next(260) - 20) }
                hits += check(screen, points, "seed \(seed), step \(step)\n\(source)")
                if testRun?.failureCount != 0 { return }
            }
        }
        XCTAssertGreaterThan(hits, 1000)
    }
}

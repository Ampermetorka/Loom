import Foundation
@testable import LoomCore
import LoomGeometry

func requestHostFrame(_ reason: UInt32) {}

enum Access {
    enum Action { case increment, decrement, edit, press }
}

struct ScrollStep {
    let newOffset: Double
    init(to offset: CGFloat, of _: Element) { newOffset = Double(offset) }
}

final class Screen {
    final class Painter { var scrolled: (Element, Double)? }
    final class Clock { var now = 0.0 }

    let painter = Painter(), clock = Clock(), actions = ScrollActions(), session: LoomLayoutSession, size: CGSize
    var reducesMotion = false, turns = 0

    init(_ data: Data, _ size: CGSize, rightToLeft: Bool) throws {
        self.size = size
        session = LoomLayoutSession(document: try Document(data: data, limits: .bundled), measurer: Cells(), trust: .app, visibleRowsOnly: true)
        session.engine.scale = 2
        session.engine.rightToLeft = rightToLeft
        session.hostRules.rowKeep = 4
        relayout()
    }

    func relayout() { _ = session.layout(in: size) }
    func finishOpening() {}
    func endGlide() {}
    func fieldIsVisible(_ e: Element) -> Bool { LoomFocusTraversal.isVisible(e, in: session.runtime, forTab: false) }

    func apply(_ step: ScrollStep, to e: Element, fromAction: Bool = false) {
        if !fromAction { actions.cancel(e) }
        if e.isPager { return turns += 1 }
        e.scrollPosition = CGFloat(step.newOffset)
        if e.kind == .scroll { e.sticksToBottom = e.scrollOffset.y >= e.maxScrollOffset - 0.5 }
    }

    func frame(_ time: Double) -> Bool {
        clock.now = time
        session.keptElements = actions.keptTargets
        relayout()
        return actions.update(self, session: session, time: time)
    }

    var scrolls: [Element] {
        var found: [Element] = []
        func visit(_ e: Element) {
            if e.kind.isScroll { found.append(e) }
            e.children.sorted { ($0.locals.last?.asInt ?? 0) < ($1.locals.last?.asInt ?? 0) && $0.parent?.isLazy == true && $1.parent?.isLazy == true }.forEach(visit)
        }
        visit(session.runtime.root)
        return found
    }
}

final class Cells: TextMeasurer {
    func measureText(_ e: Element, maxWidth: CGFloat) -> CGSize { CGSize(width: e.style.text.utf16.count * 8, height: 16) }
    func imageSize(_ e: Element) -> CGSize { CGSize(width: 16, height: 16) }
}

struct Random {
    var state: UInt64
    mutating func below(_ n: Int) -> Int {
        state &+= 0x9e37_79b9_7f4a_7c15
        var z = state
        z = (z ^ (z >> 30)) &* 0xbf58_476d_1ce4_e5b9
        z = (z ^ (z >> 27)) &* 0x94d0_49bb_1331_11eb
        return Int((z ^ (z >> 31)) % UInt64(n))
    }
    mutating func pick<T>(_ items: [T]) -> T { items[below(items.count)] }
}

let arguments = CommandLine.arguments
let folder = URL(fileURLWithPath: arguments[1])
let handlers = arguments[2].split(separator: ",").map(String.init), names = arguments[3].split(separator: ",").map(String.init)
let runs = Int(arguments[5])!, steps = Int(arguments[6])!
var random = Random(state: UInt64(arguments[4])!)
let data = try Data(contentsOf: folder.appendingPathComponent("page.loomb"))
print("page " + data.map { String(format: "%02x", $0) }.joined())

func target() -> String {
    let name = random.pick(names)
    return name.split(separator: "*", omittingEmptySubsequences: false).joined(separator: name.contains("*") ? String(random.below(320)) : "")
}

for run in 0..<runs {
    let screen = try Screen(data, CGSize(width: 300, height: 400), rightToLeft: run % 3 == 2)
    print("open \(run % 3 == 2)")
    var time = 1.0
    for _ in 0..<steps {
        var line = ""
        func ask(_ target: LoomScrollRequest.Target, _ words: String, _ name: String, keyed: Bool) {
            let animated = random.below(3) > 0
            if keyed, let scroll = screen.scrolls.first(where: { $0.style.id == name }) {
                screen.actions.glide(scroll, to: target)
                line += "glide \(name) \(words);"
            } else {
                screen.actions.requests.append((LoomScrollRequest(id: name, target: target, animated: animated), nil))
                line += "ask \(name) \(animated) \(words);"
            }
        }
        for _ in 0..<random.pick([0, 0, 1, 1, 2]) {
            let name = target(), keyed = random.below(6) == 0
            switch random.below(10) {
            case 0...3:
                let anchor = random.pick(["top", "center", "bottom", "nearest", "leading", "trailing"]), offset = random.pick([0, 0, 12, -7])
                ask(.anchor(anchor, offset: CGFloat(offset)), "anchor \(anchor) \(offset)", name, keyed: keyed)
            case 4:
                let gap = random.pick([0, 10, 40])
                ask(.reveal(gap: CGFloat(gap)), "reveal \(gap)", name, keyed: keyed)
            case 5:
                let offset = random.pick([0, 90, 1500, 100_000])
                ask(.offset(CGFloat(offset)), "offset \(offset)", names[0], keyed: keyed)
            case 6:
                let delta = random.pick([-900, -40, 60, 1200])
                ask(.by(CGFloat(delta)), "by \(delta)", names[0], keyed: keyed)
            case 7:
                let scrolls = screen.scrolls.filter { !$0.isPager }
                guard !scrolls.isEmpty else { break }
                let index = random.below(scrolls.count), delta = random.pick([-300, -25, 35, 700]), e = scrolls[index]
                screen.apply(ScrollStep(to: e.clampedScrollOffset(e.scrollPosition + CGFloat(delta)), of: e), to: e)
                line += "wheel \(index) \(delta);"
            default:
                let handler = random.pick(handlers), at = random.below(150), count = random.pick([1, 2, 7])
                _ = screen.session.runtime.handle(handler, [.int(at), .int(count)])
                line += "do \(handler) \(at) \(count);"
            }
        }
        time += random.pick([0.008, 0.016, 0.016, 0.05, 0.2])
        let moves = screen.frame(time)
        let places = screen.scrolls.map { "\(Double($0.scrollPosition))" }.joined(separator: ",")
        let rows = screen.session.runtime.lazyForEaches.reduce(0) { $0 + ($1.lazyRows ?? []).filter { $0 != nil }.count }
        print("\(line)\(time) = \(moves) \(places) \(rows) \(screen.turns)")
    }
}

import CLoomBridge
import Foundation
import LoomBridge

package struct LoomRustScroll {
    package struct Row { package let node: Int32, index: Int, place: CGFloat }
    package let instance: Int, node: Int32, identity: UInt64, offset: CGPoint, content: CGSize, size: CGSize
    package private(set) var row: Row?, lead: CGFloat = 0
    package private(set) var draggedPage: (count: Int, selected: Int, kept: Int)?
    package var isPulled: Bool {
        func beyond(_ offset: CGFloat, _ content: CGFloat, _ size: CGFloat) -> Bool { offset < 0 || offset > max(0, content - size) }
        return beyond(offset.x, content.width, size.width) || beyond(offset.y, content.height, size.height)
    }

    package typealias Motion = (flags: UInt8, deadline: Double, revision: UInt64, scrolls: [LoomRustScroll], needsHostTexts: Bool, hasLiftedRow: Bool, tab: UInt8, holdsPagers: Bool)
    package static func read(motion bytes: [UInt8]) -> Motion? {
        var reader = LoomRustReader(bytes)
        guard let flags = reader.byte(), let deadline = reader.double(), let revision = reader.integer(8) else { return nil }
        var scrolls: [LoomRustScroll] = [], needsHostTexts = false, hasLiftedRow = false, tab: UInt8 = 0, holdsPagers = false
        while !reader.isAtEnd {
            guard let instance = reader.count() else { return nil }
            if instance == UInt32.max - 3 {
                guard LoomRustSession.acceptReport(&reader, panels: true) else { return nil }
                break
            }
            if instance == UInt32.max - 1 { needsHostTexts = true; continue }
            if instance == UInt32.max - 6 {
                guard !scrolls.isEmpty, let count = reader.count(), let shown = reader.count(), let kept = reader.count() else { return nil }
                scrolls[scrolls.count - 1].draggedPage = (count, shown - 1, kept - 1)
                holdsPagers = true
                continue
            }
            if instance == UInt32.max - 4 { hasLiftedRow = true; continue }
            if instance == UInt32.max - 5 {
                guard let state = reader.byte(), state <= 3 else { return nil }
                tab = state
                continue
            }
            if instance == UInt32.max - 2 {
                guard !scrolls.isEmpty, let lead = reader.double() else { return nil }
                scrolls[scrolls.count - 1].lead = lead
                continue
            }
            guard let node = reader.integer(4).map({ Int32(truncatingIfNeeded: $0) }) else { return nil }
            if instance == UInt32.max {
                guard !scrolls.isEmpty, let index = reader.count(), let place = reader.double() else { return nil }
                scrolls[scrolls.count - 1].row = Row(node: node, index: index, place: place)
            } else {
                guard let identity = reader.integer(8), let x = reader.double(), let y = reader.double(), let content = reader.size(), let size = reader.size() else { return nil }
                scrolls.append(LoomRustScroll(instance: instance, node: node, identity: identity, offset: CGPoint(x: x, y: y), content: content, size: size))
            }
        }
        return (flags, deadline, revision, scrolls, needsHostTexts, hasLiftedRow, tab, holdsPagers)
    }
}

package struct LoomRustPlace {
    package private(set) weak var element: Element?, rows: Element?
    private let instance: Int
    package let offset: CGPoint, lead: CGFloat, row: LoomRustScroll.Row?, count: Int, content: CGSize, size: CGSize
    package var pull: CGFloat { offset.y - min(max(0, offset.y), max(0, content.height - size.height)) }

    private static let scrollStyle: Set<PropKey> = [.scrollIndicators, .contentInsets, .scrollerInsets]

    package init(_ element: Element, _ scroll: LoomRustScroll, in runtime: LoomRustSession) {
        let lists = scroll.row.map { row in runtime.lazyForEaches.filter { $0.node == row.node && $0.verticalListPlace?.scroll === element } } ?? []
        (self.element, rows, count) = (element, lists.count == 1 ? lists[0] : nil, lists.first?.rowCount ?? 0)
        (instance, offset, lead, row, content, size) = (scroll.instance, scroll.offset, scroll.lead, scroll.row, scroll.content, scroll.size)
        var unused: UInt8 = 0
        guard element.kind == .scroll, runtime.document.node(scroll.node, is: LOOM_NODE_LIVE_SCROLL_STYLE), let page = runtime.pageSession?.handle, let bytes = try? page.use({ loom_page_element_into($0, UInt32(scroll.instance), &unused, 0) }).bytes() else { return }
        var reader = LoomRustReader(bytes)
        guard reader.byte() == NodeKind.scroll.rawValue, let props = reader.properties() else { return }
        element.updateStyle { style in for (key, value) in props where Self.scrollStyle.contains(key) { style.apply(key, value) } }
    }

    private func distance() -> CGFloat? {
        guard let element, element.rendered || element.scrollPosition != 0 else { return nil }
        if let rows, let row, rows.offsetsValid, let place = rows.verticalListPlace, place.scroll === element, row.index <= rows.rowOffsets.count {
            let top = row.index < rows.rowOffsets.count ? rows.rowOffsets[row.index] : rows.totalHeight
            return row.place.isFinite ? row.place - (top + place.top - element.scrollPosition) : element.scrollPosition - offset.y
        }
        return element.scrollPosition - (element.kind == .hscroll ? offset.x : offset.y)
    }

    package func request() -> Value? {
        guard let distance = distance(), abs(distance) > 0.01 else { return nil }
        return .list([.int(instance), .double(Double(distance))] + (element?.kind == .scroll ? [.double(Double(offset.y))] : []))
    }
}

public struct LoomPinRows: Equatable {
    public let offsets, heights: [CGFloat]
    public let origin: CGFloat
    @usableFromInline var indices: [Value: Int]

    public init(offsets: [CGFloat], heights: [CGFloat], origin: CGFloat, indices: [Value: Int]) {
        (self.offsets, self.heights, self.origin, self.indices) = (offsets, heights, origin, indices)
    }

    package private(set) var displayed: [Int: Value] = [:]
    package init?(_ reply: LoomRustReader?) {
        guard var reader = reply, let shown = reader.counts(),
              let origin = reader.double(), let count = reader.count() else { return nil }
        var offsets: [CGFloat] = [], heights: [CGFloat] = []
        for _ in 0..<count {
            guard let offset = reader.double(), let height = reader.double() else { return nil }
            offsets.append(offset); heights.append(height)
        }
        let visible = Set(shown)
        self.init(offsets: offsets, heights: heights, origin: origin, indices: [:])
        for index in 0..<count {
            guard let key = reader.value() else { return nil }
            if indices[key] == nil { indices[key] = index }
            if visible.contains(index) { displayed[index] = key }
        }
    }

    @inlinable public func index(of key: Value) -> Int? {
        indices[key].flatMap { offsets.indices.contains($0) && $0 < heights.count ? $0 : nil }
    }
}

extension Element {
    public var firstScrollDescendant: Element? {
        if kind == .scroll { return self }
        for child in children where hostsChosenAlternative(child) {
            if let scroll = child.firstScrollDescendant { return scroll }
        }
        return nil
    }

    public var verticalListPlace: (scroll: Element, top: CGFloat)? { layoutParent?.kind == .hlist ? nil : listPlace }

    package var listPlace: (scroll: Element, top: CGFloat)? {
        guard let list = layoutParent else { return nil }
        let across = list.kind == .hlist, leading = across ? list.style.logicalPadding.leading : list.style.padding.top
        var place = leading, node = list
        while true {
            place += across ? node.frame.minX : node.frame.minY
            guard let parent = node.layoutParent else { return nil }
            if parent.kind.isScroll {
                guard (parent.kind == .hscroll) == across, !parent.isPager, !across || parent.rightToLeft == list.rightToLeft else { return nil }
                return (parent, parent.startsAtRight ? parent.frame.width + 2 * leading - list.frame.width - place : place)
            }
            node = parent
        }
    }

    package var startsAtRight: Bool { kind == .hscroll && rightToLeft }
}

package final class LoomPinLayers {
    package struct Layer {
        package let node, ordinal: UInt32
        package fileprivate(set) var local: CGFloat, fixed: Bool
    }

    package struct Movement {
        package let hop: (distance: CGFloat, duration: Double, timing: LoomTiming)?
        package let shared: Bool
        package let begin: Double
        package let release: [(time: Double, value: CGFloat)]
    }

    package init() {}

    package var source: UInt64 = 0, holding = false
    package private(set) var sourceScroll: Int?
    package var release: (duration: Double, timing: LoomTiming)?
    package var presentation = Value.null
    package private(set) var offset: CGFloat = 0, changed = false, reset = false, departing = false, pendingRelease = false
    package private(set) var deadline = Double.infinity
    package private(set) var layers: [UInt64: Layer] = [:], movements: [UInt64: Movement] = [:]

    var settings: Value {
        var transition = Value.null
        if let release, release.duration > 0 {
            let curve = LoomTimingCurve(release.timing)
            transition = .list([release.duration, curve.x1, curve.y1, curve.x2, curve.y2].map(Value.double))
        }
        return .list([.int(Int(truncatingIfNeeded: source)), .bool(holding), transition, presentation])
    }

    func read(_ data: inout LoomRustReader) -> Bool {
        guard let flags = data.byte() else { return false }
        if flags & 8 != 0 {
            guard let instance = data.count() else { return false }
            sourceScroll = instance == UInt32.max ? nil : instance
        }
        guard let due = flags & 4 == 0 ? Double.infinity : data.double() else { return false }
        deadline = due
        let rebuilding = flags & 1 != 0
        reset = reset || rebuilding
        departing = flags & 2 != 0
        pendingRelease = flags & 16 != 0
        changed = changed || reset || flags & (32 | 128) != 0
        if case .list = presentation {
            guard let y = data.double() else { return false }
            offset = CGFloat(y)
        }
        if rebuilding {
            guard let count = data.count() else { return false }
            movements.removeAll(keepingCapacity: true)
            layers.removeAll(keepingCapacity: true)
            layers.reserveCapacity(count)
            for _ in 0..<count {
                guard let id = data.integer(8), let ordinal = data.integer(4), let node = data.integer(4),
                      let local = data.double(), let fixed = data.byte() else { return false }
                layers[id] = Layer(node: UInt32(node), ordinal: UInt32(ordinal), local: CGFloat(local), fixed: fixed != 0)
            }
        }
        if flags & 128 != 0 {
            guard let count = data.count() else { return false }
            for _ in 0..<count {
                guard let id = data.integer(8), let local = data.double(), let fixed = data.byte(), let distance = data.double() else { return false }
                layers[id]?.local = CGFloat(local)
                layers[id]?.fixed = fixed != 0
                var hop: (CGFloat, Double, LoomTiming)?
                if distance != 0 {
                    guard let duration = data.double(), let a = data.double(), let b = data.double(), let c = data.double(), let d = data.double() else { return false }
                    hop = (CGFloat(distance), duration, .bezier(a, b, c, d))
                }
                guard let shared = data.byte(), let count = shared != 0 ? 0 : data.count(),
                      let begin = count == 0 ? 0.0 : data.double() else { return false }
                var path: [(Double, CGFloat)] = []
                path.reserveCapacity(count)
                for _ in 0..<count {
                    guard let time = data.double(), let value = data.double() else { return false }
                    path.append((time, CGFloat(value)))
                }
                movements[id] = Movement(hop: hop, shared: shared != 0, begin: begin, release: path)
            }
        }
        release = nil
        return data.isAtEnd
    }

    package func presented() {
        changed = false
        reset = false
        movements.removeAll(keepingCapacity: true)
    }

    package func shift(_ id: UInt64) -> CGFloat? { layers[id].map { $0.local - ($0.fixed ? 0 : offset) } }
}

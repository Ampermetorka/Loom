import Foundation
import LoomGeometry
import LoomCore

extension LoomView {
    @_spi(LoomTools) public func agentProbe(element: String?, question: String?, tokens: Int) -> [Value] {
        inspectionValues(agentTree(limit: 400, details: true, element: element, question: question, tokens: tokens))
    }
}

extension Document {
    func inspect(_ details: Bool, _ ask: ([Value]) -> LoomRustReader?, keeping previous: (UInt64) -> Element? = { _ in nil }, _ visit: (UInt64, Element, Int, String) -> Bool) {
        var skip = 0
        while var r = ask([.string("inspect"), .int(skip), .int(128), .bool(details)]), let next = r.count() {
            while !r.isAtEnd {
                guard let length = r.count(), var record = r.slice(length), let depth = record.count(), let path = record.text(),
                      let identity = record.integer(8), let node = record.count(), let direction = record.byte(), let frame = record.rect() else { return }
                let proposal = direction & 4 == 0 ? nil : record.size()
                guard let element = record.target(self, node, previous(identity), true) else { return }
                element.adoptRustFrame(frame, direction: direction, rendered: true, proposal: proposal)
                if !visit(identity, element, depth, path) { return }
            }
            guard next > skip else { return }
            skip = next
        }
    }
}

@_spi(LoomTools) extension LoomPageView {
    public func inspectionRows() -> [[String: Any]] { (self as? LoomView)?.inspectionRows() ?? inspection(.everything) }

    public func agentTree(limit: Int, details: Bool = false, element: String? = nil, question: String? = nil, tokens: Int = 8000) -> [[String: Any]] {
        (self as? LoomView)?.agentTree(limit: limit, details: details, element: element, question: question, tokens: tokens)
            ?? inspection(ElementInspectionQuery(limit: limit, details: details, element: element, question: question, tokens: tokens))
    }

    private func inspection(_ query: ElementInspectionQuery) -> [[String: Any]] {
        guard let session = rowSession else { return [] }
        if hasPendingUpdate { updateNow() }
        return LoomElementInspector(self, session, \.frame, { $0.isInteractive(nativeKinds: []) }).projectedTree(query) { details, visit in
            session.document.inspect(details, { session.handle?.observe($0) }) { visit($1, $2, $3) }
        }
    }
}

typealias LoomViewInspection = LoomElementInspector

extension LoomElementInspector {
    init(_ view: LoomView) {
        self.init(view, view.runtime, view.drawnFrameInRoot, view.isInteractive, active: view.activeElement, pressed: view.pressed, hovered: view.hovered)
    }

    init(_ view: any LoomPageView, _ runtime: LoomRustSession, _ frame: @escaping (Element) -> CGRect, _ isInteractive: @escaping (Element) -> Bool,
         active: Element? = nil, pressed: Element? = nil, hovered: Element? = nil) {
        self.init(runtime: runtime, bounds: view.bounds, activeElement: active, pressed: pressed, hovered: hovered, drawnFrameInRoot: frame, isInteractive: isInteractive,
                  inspectionColor: { view.theme.color($0, default: "text").converted(to: LoomRasterSpace.sRGB, intent: .defaultIntent, options: nil)?.components },
                  inspectionText: { style, width in
            let font = view.theme.font(style.font)
            func shape(_ width: CGFloat) -> LoomTextMeasure.Shaped? { LoomTextMeasure.shape(style.text, font: font, kern: style.kerning, maxWidth: width, lineLimit: nil) }
            guard let full = shape(1_000_000) else { return ("\(font.fontName) \(font.pointSize)", nil, 0) }
            return ("\(font.fontName) \(font.pointSize)", full.width, width.flatMap(shape)?.lines.count ?? 0)
        })
    }
}

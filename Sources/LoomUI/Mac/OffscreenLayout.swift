import CLoomBridge
import CLoomMacDisplay
import Foundation
import LoomBridge
import LoomCore

extension TextSystem {
    private static let hostKey = "Loom.OffscreenHost"
    private static let ask: LoomRustAsk = { _, kind, request, length in
        guard let (text, environment) = Thread.current.threadDictionary[TextSystem.hostKey] as? (TextSystem, LoomEnvironment) else { return }
        var bytes = [UInt8](repeating: 0, count: length)
        guard LoomRustRead(request, &bytes, length) else { return }
        var reader = LoomRustReader(bytes)
        let answer: [UInt8]?
        if kind == 3 {
            guard let code = reader.byte().flatMap(Builtin.init(rawValue:)), code == .l10n || code == .l10nPlural,
                  let args = reader.values(), var key = args.first?.text else { return }
            if code == .l10nPlural, !key.hasSuffix("_other") { key += "_other" }
            let value = args.count == 1 ? environment.localized(key) : environment.formatted(key, Array(args.dropFirst()))
            answer = value.map { LoomRustPacket(.string($0)).bytes }
        } else {
            answer = text.measurement(kind, reader)
        }
        if let answer { _ = LoomRustReply(request, answer, answer.count) }
    }

    private func inspect(_ document: Document, environment: LoomEnvironment, state: [String: Value], trust: LoomTrust, width: CGFloat) -> LoomRustReader? {
        let thread = Thread.current.threadDictionary, previous = thread[Self.hostKey]
        thread[Self.hostKey] = (self, environment)
        defer { thread[Self.hostKey] = previous }
        let slots = state.compactMap { name, value in document.slot(named: name).map { Value.list([.int($0), value]) } }
        let surface: Value = .list([.int(0), .int(0), .int(0), .int(1), .int(2), .int(0), .null, .int(0)])
        let config = LoomRustPacket(.list([surface, .list([]), .list(slots), .record([:]), .null, .bool(true)]), compact: true).bytes
        let data = [UInt8](document.withoutBehaviour().encoded())
        guard let page = LoomRustHandle(LoomRustOpenPage(data, data.count, UInt32(trust.rawValue), config, config.count, 0, Self.ask)) else { return nil }
        let query = LoomRustPacket(.list([.string("offscreen"), .double(width)])).bytes
        return withExtendedLifetime(page) { (try? loom_page_observe(page.id, query, query.count).bytes()).map { LoomRustReader($0) } }
    }

    func measurement(_ kind: UInt32, _ request: LoomRustReader) -> [UInt8]? {
        var request = request
        switch kind {
        case 0:
            guard let width = request.double(), request.integer(8) != nil else { return nil }
            var fallback = request, style = Style()
            guard let leaf = request.readLeaf(into: &style) else { return nil }
            let maxWidth: CGFloat = width.isFinite ? CGFloat(width) : .greatestFiniteMagnitude
            let size: CGSize, broke: Bool?
            if !style.hasCounter {
                let box = self.box(style, font: leaf.font, foreground: leaf.foreground, maxWidth: maxWidth)
                (size, broke) = (box.size, self.textBrokeLines(box))
            } else {
                guard let rows = fallback.rows(), let made = Element.detached(rows, vectors: [], contentOnly: true) else { return nil }
                (size, broke) = withExtendedLifetime(made.ancestors) { (self.measureText(made.element, maxWidth: maxWidth), self.textBrokeLines(made.element)) }
            }
            var out = LoomRustPacket.size(size); out[5] = 3; out.append(broke == true ? 2 : broke == false ? 1 : 0); return out
        case 1: var style = Style(); return request.readLeaf(into: &style).map { LoomRustPacket.size(self.imageSize(style, font: $0.font)) }
        case 10:
            guard let height = request.double(), let leaf = request.hostedLeaf() else { return nil }
            let baseline: CGFloat?
            if leaf.kind == .textField { baseline = self.fieldBaseline(leaf, height: height) }
            else {
                _ = self.measureText(leaf, maxWidth: .greatestFiniteMagnitude)
                baseline = self.firstBaseline(leaf)
            }
            return baseline.map { LoomRustPacket.size(CGSize(width: 0, height: $0)) }
        default: return nil
        }
    }

    public func inspectLayout(document: Document, state: [String: Value], environment: LoomEnvironment, trust: LoomTrust, maxWidth: CGFloat,
                              _ visit: (String, CGRect, Bool, String?, FontSpec) -> Void) -> CGSize? {
        guard var result = inspect(document, environment: environment, state: state, trust: trust, width: maxWidth), let size = result.size() else { return nil }
        while !result.isAtEnd {
            guard let rect = result.rect(), let leaf = result.byte(), let id = result.text(), let n = result.count(), var data = result.slice(n) else { return nil }
            var style = Style()
            if n == 0 { visit(id, rect, leaf != 0, nil, style.font) }
            else if let label = data.readLeaf(into: &style) { visit(id, rect, leaf != 0, style.text, label.font) }
            else { return nil }
        }
        return size
    }
}

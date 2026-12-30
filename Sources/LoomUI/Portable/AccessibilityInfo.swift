import Foundation
import LoomCore

struct LoomRecital {
    let nonce = UInt64.random(in: .min ... .max)
    var secrets: [UInt32: String] = [:]
    var listed: [UInt32] { secrets.isEmpty ? [] : [UInt32(truncatingIfNeeded: nonce >> 32), UInt32(truncatingIfNeeded: nonce)] + Array(secrets.keys) }

    func said(_ text: String) -> String {
        secrets.isEmpty ? text : LoomSpokenContent.recite(text, nonce, secrets)
    }
}

struct LoomAccessibilityInfo: Equatable {
    var role: LoomAccessibilityRole, label: String, value: LoomAccessibilityValue? = nil, help: String? = nil, enabled: Bool
}

enum LoomShownControl {
    case step(Int)
    case chart(ChartType, seriesCount: Int)
    case chartPreview(ClosedRange<Double>, zoomed: Bool)
    case chartLegend([ChartSeries], visible: [Bool])
}

protocol LoomAccessibilityHost: AnyObject {
    var runtime: LoomRustSession { get }
    var trust: LoomTrust { get }
    func isInteractive(_ e: Element) -> Bool
    func styledText(_ e: Element) -> LoomAccessibilityText?
    func shownControl(_ e: Element) -> LoomShownControl?
}

extension LoomAccessibilityHost {
    func accessibilityPressAction(for element: Element) -> Int32? { element.accessibilityPressAction(trust: trust) }

    func accessibilityTextLinks(_ e: Element) -> LoomAccessibilityText? { e.kind == .text ? styledText(e) : nil }

    func singleLink(_ e: Element) -> String? { e.singleLink(in: accessibilityTextLinks(e)) }

    func valueWhileBusy(_ value: LoomAccessibilityValue?, of e: Element, loading: String) -> LoomAccessibilityValue? {
        guard runtime.hasBusy, e.isInBusySubtree, isInteractive(e) else { return value }
        return LoomAccessibilityValue.whileBusy(value, loading: loading)
    }
}

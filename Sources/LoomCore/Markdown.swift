import CLoomBridge; import Foundation

extension LoomRichMarkdown {
    package static let linksOnly = "links"
    package static let search: UInt64 = {
        if ("**\u{1ACF}" as NSString).range(of: "**").location != 0 { return UInt64(LOOM_MARKDOWN_UNICODE_17) }
        if ("**\u{0CC7}" as NSString).range(of: "**").location == 0 { return UInt64(LOOM_MARKDOWN_UNICODE_15) }
        return 0
    }()

    static func mayHoldMarkers(_ text: String, rich: Bool, bold: Bool = true) -> Bool {
        loom_markdown_may_hold(text, text.utf8.count, rich, bold)
    }

    @inline(__always) package static func appendLink(_ target: String, range: NSRange, to links: inout [(range: NSRange, target: String)], limit: Int = .max) {
        let action = loom_span_region(range.location, range.length, links.last?.range.upperBound ?? -1, limit)
        guard action != 0 else { return }
        if action == 2, let last = links.last, LoomText.identical(last.target, target) {
            links[links.count - 1].range.length += range.length
        } else {
            links.append((range, target))
        }
    }
}

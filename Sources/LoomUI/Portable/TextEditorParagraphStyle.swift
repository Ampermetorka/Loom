import Foundation
import LoomCore

struct TextEditorParagraphStyle: Equatable {
    enum Edge: Int { case left, right, center }

    var alignment = Edge?.none
    var isJustified = false
    var baseIsRightToLeft: Bool?
    var firstIndent: CGFloat = 0
    var indent: CGFloat = 0
    var tailIndent: CGFloat = 0
    var lineSpacing: CGFloat = 0
    var spacingBefore: CGFloat = 0
    var spacing: CGFloat = 0
    var lineHeightMultiple: CGFloat = 0
    var minimumLineHeight: CGFloat = 0
    var maximumLineHeight: CGFloat = 0
}

protocol TextEditorInlineItem: AnyObject {
    var text: String { get }
    var box: InlineAttachmentBox { get }
    func box(in fields: [NSAttributedString.Key: Any]) -> InlineAttachmentBox
}

extension TextEditorInlineItem {
    func box(in _: [NSAttributedString.Key: Any]) -> InlineAttachmentBox { box }
}

extension LoomTextInlineAttachment: TextEditorInlineItem {}

#if LOOM_PORTABLE
final class TextEditorParagraphValue: LoomAttributeValue {
    let style: TextEditorParagraphStyle

    init(_ style: TextEditorParagraphStyle) { self.style = style }

    override func isEqual(_ object: Any?) -> Bool { (object as? TextEditorParagraphValue)?.style == style }
    override var hash: Int { style.indent.hashValue ^ style.firstIndent.hashValue }
}

extension TextEditorParagraphStyle {
    init(_ value: Any?) { self = (value as? TextEditorParagraphValue)?.style ?? Self() }

    static func aligned(_ value: Any?, toRight: Bool) -> Any {
        var style = Self(value)
        style.alignment = toRight ? .right : nil
        style.isJustified = false
        return TextEditorParagraphValue(style)
    }
}

extension LoomTypesetter {
    static func color(_ value: Any?) -> LoomColor? { LoomColor.attribute(value) }
}
#endif

import Foundation
import LoomCore

struct LoomAccessibilityGroupContext: Equatable {
    let voiceOver: Bool, segmentParent: ObjectIdentifier?, focus: UInt64?
}

extension LoomView: LoomAccessibilityHost {
    func hasNativeView(_ e: Element) -> Bool { nativeView(for: e) != nil }

    func offersTextActions(_ e: Element) -> Bool { textBox(e)?.actions.isEmpty == false && LoomTextActionRules.handler(of: e) != nil }

    func styledText(_ e: Element) -> LoomAccessibilityText? {
        if rustDeferredLayout, LoomHostText.id(e.style.spans) != nil { e.textLayout = textBox(e) }
        if let box = e.textLayout as? TextBox, box.key.host != nil { return (box.string, box.links) }
        guard TextSystem.hasMarkup(e) else { return nil }
        let markup = TextSystem.markup(e)
        return (markup.string as NSString, markup.links)
    }

    func secretText(_ e: Element) -> String? { textSystem.secretText(for: e.style.secretText, format: e.style.secretFormat) }

    func shownControl(_ e: Element) -> LoomShownControl? {
        nil
    }
}

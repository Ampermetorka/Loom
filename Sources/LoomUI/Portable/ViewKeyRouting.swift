import LoomCore

public extension LoomView {
    static func keyName(_ event: LoomInputEvent) -> String? { LoomKeyNames.navigation(event.keyCode) }

    static let keyFieldKeyCodes: [UInt16] = [48, 123, 124]

    internal func focusTakesKey(_ name: String) -> Bool {
        guard focused != nil, let focusHandle else { return false }
        return presentedPage?.focusTakes(name, from: focusHandle) != false
    }
}

public extension LoomPageView {
    internal var allowsKeys: Bool {
        if let view = self as? LoomView { return LoomDocumentModal.allowsKeys(view) }
        guard let window, let top = LoomDocumentModal.presented.last(where: { $0.blocksContentInteraction && $0.rootView.view.isPlaced && $0.isPresented(in: window) }) else { return true }
        return isDescendant(of: top.rootView.view) || top.content.map { isDescendant(of: $0.view) } == true
    }

    func keyFieldTakes(_ keyCode: UInt16) -> Bool {
        LoomView.keyFieldKeyCodes.contains(keyCode) && ((self as? LoomView)?.focusesKeyField ?? (window?.focusTarget === self && rowSession?.document.has(.keyEntry) == true))
    }

    func reservesNavigationKey(_ name: String) -> Bool {
        guard window?.focusTarget === self, allowsKeys else { return false }
        if let view = self as? LoomView { return !view.focusesKeyField && (name == "tab" ? view.focused != nil : view.focusTakesKey(name)) }
        return rowSession?.handle?.focusTakes(name == "tab" ? "" : name) == true
    }

    func passEvent() {
        rowSession?.eventPassed = true
        #if LOOM_PORTABLE
        (self as? LoomView)?.surface.passEvent()
        #endif
    }

    @discardableResult
    func handleTaking(_ name: String, _ arguments: [Value] = [], directInput: Bool = false) -> Bool {
        guard let session = rowSession, name != "key" && name != "fieldKey" || allowsKeys else { return false }
        let outer = session.eventPassed
        session.eventPassed = false
        defer { session.eventPassed = outer }
        return ((self as? LoomView)?.handle(name, arguments, directInput: directInput) ?? session.handle(name, arguments, directInput: directInput)) && !session.eventPassed
    }

    func fieldKey(_ name: String, send: Bool) -> Bool {
        guard rowSession?.hasHandler("fieldKey") == true, let id = focusedFieldId else { return false }
        return handleTaking("fieldKey", [.string(name), .string(id), .bool(send)])
    }
}

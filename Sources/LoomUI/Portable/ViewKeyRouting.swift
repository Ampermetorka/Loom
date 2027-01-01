import LoomCore

public extension LoomPlatformView {
    static func keyName(_ event: LoomInputEvent) -> String? { LoomKeyNames.navigation(event.keyCode) }

    static let keyFieldKeyCodes: [UInt16] = [48, 123, 124]
}

extension LoomView {
    func focusTakesKey(_ name: String) -> Bool {
        guard focused != nil, let focusHandle else { return false }
        return presentedPage?.focusTakes(name, from: focusHandle) != false
    }
}

public extension LoomPageView {
    package var allowsKeys: Bool {
        window?.modals.top(placed: !(self is LoomView))?.contains(self) ?? true
    }

    internal var coveredByModal: Bool { window?.modals.covers(self) == true }

    func keyFieldTakes(_ keyCode: UInt16) -> Bool {
        LoomPlatformView.keyFieldKeyCodes.contains(keyCode) && ((self as? LoomView)?.focusesKeyField ?? (window?.focusTarget === self && rowSession?.document.has(.keyEntry) == true))
    }

    func reservesNavigationKey(_ name: String) -> Bool {
        guard window?.focusTarget === self, allowsKeys else { return false }
        if let view = self as? LoomView { return !view.focusesKeyField && (name == "tab" ? view.focused != nil : view.focusTakesKey(name)) }
        return rowSession?.handle?.focusTakes(name == "tab" ? "" : name) == true
    }

    func extendsSelection(_ event: LoomInputEvent) -> Bool {
        guard [123, 124].contains(event.keyCode), event.eventModifiers.intersection([.shift, .control, .option, .command]) == .shift,
              window?.focusTarget === self, allowsKeys,
              rowSession?.handle?.observe([.string("selectionKey"), .bool(event.keyCode == 124)])?.firstFlag == true else { return false }
        needsLayout = true
        return true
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

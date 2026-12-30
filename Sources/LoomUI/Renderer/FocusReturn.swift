#if LOOM_PORTABLE
import LoomCore

public struct LoomHeldFocus {
    fileprivate weak var screen: Screen?
    public fileprivate(set) weak var element: Element?
    fileprivate let selection: Range<Int>?
    fileprivate let part: UInt32?
}

extension Screen {
    public func heldFocus() -> LoomHeldFocus? {
        guard let element = rustFieldElement ?? focused else { return nested.values.lazy.compactMap { $0.heldFocus() }.first }
        let part = element.kind == .timePicker ? accessNodes(readsSensitive: false).first { $0.screen === self && $0.focused && $0.part > 0 }?.part : nil
        return LoomHeldFocus(screen: self, element: element, selection: activeEditor == nil ? nil : fieldSelection, part: part)
    }

    public func giveBack(_ held: LoomHeldFocus) -> Bool {
        guard wantedFocus == nil, !holdsKeyboard, let screen = held.screen, let e = held.element,
              !e.style.disabled, LoomFocusTraversal.isVisible(e, in: screen.runtime, forTab: false) else { return false }
        if Field.takes(e) || e.kind == .timePicker {
            guard screen.focusInput(e, selectAll: false) else { return false }
            for _ in 1..<(held.part ?? 1) { screen.rustKey("right", modifiers: 0, window: nil, reserved: true) }
            screen.fieldSelection = held.selection
        } else { screen.focusControl(e) }
        return screen.rustFieldElement === e || screen.focused === e
    }
}
#endif

import Foundation
import LoomCore

protocol DocumentModalMember: AnyObject {
    var hostWindow: LoomHostWindow { get }
    var isClosing: Bool { get }
    var isPassive: Bool { get }
}

struct ModalInputMonitors {
    private var monitors: [ObjectIdentifier: LoomEventMonitor] = [:]

    mutating func replace(for owner: AnyObject, with make: () -> LoomEventMonitor) {
        remove(for: owner)
        monitors[ObjectIdentifier(owner)] = make()
    }

    mutating func remove(for owner: AnyObject) {
        monitors.removeValue(forKey: ObjectIdentifier(owner))?.cancel()
    }
}

extension LoomDocumentModal.Input {
    init?(_ event: LoomInputEvent, in window: LoomHostWindow) {
        guard event.eventWindow === window else { return nil }
        self.init(keyCode: event.eventKind == .keyDown ? event.keyCode : nil)
    }
}

extension ModalStack where Modal: DocumentModalMember {
    func receives(_ input: LoomDocumentModal.Input, _ modal: Modal, in window: LoomHostWindow) -> Bool {
        modal.isClosing || last(where: { $0.hostWindow === window && input.reaches(passivePreview: $0.isPassive) }) === modal
    }
}

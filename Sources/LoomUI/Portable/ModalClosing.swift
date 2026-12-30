import Foundation
import LoomCore

protocol ModalDismissing: ModalStackMember {
    associatedtype Overlay: AnyObject
    var window: Window? { get }
    var isClosing: Bool { get }
    var key: String? { get }
    var isClosable: Bool { get }
    var overlayPresentation: Overlay? { get }
    func isPresented(in window: Window) -> Bool
}

extension ModalStack where Modal: ModalDismissing {
    func replaced(by key: String?, in window: Modal.Window?, overlay: Modal.Overlay?) -> LazyFilterSequence<[Modal]> {
        let candidates = overlay == nil && key != nil ? presented : []
        return candidates.lazy.filter { $0.key == key && $0.window === window && $0.overlayPresentation == nil }
    }

    func closable(in window: Modal.Window?) -> LazyFilterSequence<[Modal]> {
        presented.lazy.filter { modal in modal.isClosable && (window.map(modal.isPresented) ?? true) }
    }

    func presented(over overlay: Modal.Overlay) -> LazyFilterSequence<[Modal]> {
        presented.lazy.filter { $0.overlayPresentation === overlay }
    }
}

enum ModalClosing: Equatable {
    enum Request: Equatable {
        case common
        case withoutMorph
        case after(Double)
        case flight(to: CGRect)

        var skipsMotion: Bool {
            if case .after = self { return true }
            return false
        }
    }

    case now
    case later(Double)
    case fade(flight: CGRect?)

    init(_ request: Request, hasLayer: Bool) {
        switch request {
        case let .after(delay):
            self = delay > 0 ? .later(delay) : .now
        case .common, .withoutMorph:
            self = hasLayer ? .fade(flight: nil) : .now
        case let .flight(target):
            self = hasLayer ? .fade(flight: target) : .now
        }
    }

    static func dropsContent(preservesFocus: Bool, isInside: Bool) -> Bool {
        preservesFocus && isInside
    }
}

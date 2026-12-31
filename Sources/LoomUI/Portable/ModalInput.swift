import Foundation
import LoomCore

extension LoomDocumentModal.Bindings {
    func consumes(_ input: LoomDocumentModal.Input, composing: @autoclosure () -> Bool) -> Bool {
        if input == .press {
            closingPress?()
            return pointer?() == .invoked
        }
        guard !composing() else { return false }
        let handler = input == .escape ? escape : input == .enter ? enter : self.any
        return handler?() == .invoked
    }
}

extension LoomDocumentModal {
    enum Input: Equatable {
        case press
        case escape
        case enter
        case key

        init(keyCode: UInt16?) {
            guard let keyCode else {
                self = .press
                return
            }
            switch LoomKeyNames.navigation(keyCode) {
            case "escape": self = .escape
            case "return": self = .enter
            default: self = .key
            }
        }

        func reaches(passivePreview: Bool) -> Bool {
            self == .escape || !passivePreview
        }
    }
}

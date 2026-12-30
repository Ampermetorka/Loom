import Foundation
import LoomCore

extension Screen {
    public func reportSteps() {
        if drawsRustPage && document.nodes.contains(where: { $0.kind == .stepSlider }) { hostedPointer([[.int(11)]], at: .zero, modifiers: 0) }
        for child in nestedScreens { child.reportSteps() }
    }
}

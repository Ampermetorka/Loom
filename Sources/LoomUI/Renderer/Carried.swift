#if LOOM_PORTABLE
import Foundation
import LoomCore
@_spi(LoomDesktop) import LoomUI

extension Screen {
    public struct Carried {
        let view: LoomReloadState
        let field: (id: String, selection: Range<Int>)?
        var slots: [String: Value] { view.slots }

        public init(_ screen: Screen) {
            view = LoomReloadState(screen.runtime)
            let input = screen.rustFieldElement ?? screen.painter.field?.element
            field = input.flatMap(LoomFocusTraversal.fieldId).flatMap { id in screen.fieldSelection.map { (id, $0) } }
        }
    }
}
#endif

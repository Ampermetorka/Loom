import Foundation

package struct LoomRowMargins {
    package var list: CGFloat?
    static let standard: CGFloat = 0.5

    package init(_ document: Document) {
        guard let margin = document.meta["lazyMargin"]?.asDouble, margin.isFinite, margin >= 0 else { return }
        list = CGFloat(margin)
    }
}

import Foundation
import LoomCore

final class StepThumb {
    public let element: Element
    var state = LoomStepSliderState()
    var lens = ThumbLens()

    init(_ element: Element) { self.element = element }
}

extension Screen {
    private func stepThumb(_ e: Element) -> StepThumb {
        if let thumb = painter.stepThumbs[ObjectIdentifier(e)] { return thumb }
        let thumb = StepThumb(e)
        _ = thumb.state.show(currentValue(e.style), count: e.style.stepCount, changed: false, at: clock.now)
        painter.stepThumbs[ObjectIdentifier(e)] = thumb
        return thumb
    }

    func shownStep(_ e: Element) -> Int {
        let value = painter.stepThumbs[ObjectIdentifier(e)].map { Double($0.state.target) } ?? currentValue(e.style)
        return LoomStepSliderGeometry.index(of: value, count: e.style.stepCount)
    }

    public func reportSteps() {
        if drawsRustPage && document.nodes.contains(where: { $0.kind == .stepSlider }) { hostedPointer([[.int(11)]], at: .zero, modifiers: 0) }
        for child in nestedScreens { child.reportSteps() }
    }

    func chooseStep(_ step: Double, in e: Element) {
        let thumb = stepThumb(e)
        guard let index = thumb.state.step(LoomStepSliderGeometry.index(of: step, count: e.style.stepCount) - thumb.state.current) else { return }
        change(e, .int(index))
    }
}

extension Painter {
    private func markers(_ e: Element) -> [TextBlock] {
        LoomStepOption.markers(e.style.markers).map { type.line("A", palette.face(FontSpec(size: $0)), Ink(0, 0, 0)) }
    }

    func track(_ e: Element) -> LoomStepSliderGeometry {
        let s = e.style
        return LoomStepSliderGeometry(size: e.frame.size, count: s.stepCount, insets: s.logicalPadding, titled: s.stepsTitled, markerWidths: markers(e).map(\.size.width), scale: CGFloat(scale))
    }
}

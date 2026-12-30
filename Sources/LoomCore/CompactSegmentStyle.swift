import Foundation

public struct LoomCompactSegmentStyle: Equatable {
    public let height: CGFloat
    public let fontSize: CGFloat
    public let minimumSlotWidth: CGFloat
    public let titleInset: CGFloat
    public let selectionInset: CGFloat
    public let springDuration: TimeInterval
    public let track: ColorRef
    public let selection: ColorRef
    public let inactiveText: ColorRef
    public let rightToLeft: Bool

    public init(height: CGFloat, fontSize: CGFloat, minimumSlotWidth: CGFloat, titleInset: CGFloat,
                selectionInset: CGFloat, springDuration: TimeInterval, track: ColorRef, selection: ColorRef, inactiveText: ColorRef,
                rightToLeft: Bool = false) {
        self.height = height
        self.fontSize = fontSize
        self.minimumSlotWidth = minimumSlotWidth
        self.titleInset = titleInset
        self.selectionInset = selectionInset
        self.springDuration = springDuration
        self.track = track
        self.selection = selection
        self.inactiveText = inactiveText
        self.rightToLeft = rightToLeft
    }

    public func slotWidths(_ labelSizes: [CGSize]) -> [CGFloat] {
        labelSizes.map { max(minimumSlotWidth, ceil($0.width) + titleInset * 2) }
    }
}

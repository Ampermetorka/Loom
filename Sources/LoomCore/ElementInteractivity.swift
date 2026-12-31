import Foundation

public extension Element {
    func inHitShape(_ point: CGPoint, hosted: Bool? = nil) -> Bool {
        hosted ?? (!style.roundHit || Self.inHitCircle(frame.size, point))
    }
    package static func inHitCircle(_ size: CGSize, _ point: CGPoint) -> Bool {
        let radius = min(size.width, size.height) / 2, x = point.x - size.width / 2, y = point.y - size.height / 2
        return x * x + y * y <= radius * radius
    }
    var opensMenu: Bool { style.onMenu != nil && !style.disabled }
    var menuOwner: Element? { sequence(first: self, next: \.parent).first(where: \.opensMenu) }

    var isInteractive: Bool {
        if style.disabled && style.onTap == nil { return false }
        switch kind {
        case .toggle: return style.binding != nil || style.onTap != nil || style.onChange != nil
        case .slider: return style.binding != nil || style.onChange != nil
        case .stepSlider: return !style.disabled && (style.binding != nil || style.onChange != nil)
        case .pieChart: return true
        case .segments, .chart, .chartPreview, .chartLegend, .button: return !style.disabled
        default: return style.onTap != nil || style.onLongPress != nil
        }
    }
}

package enum LoomHitClip {
    package static func cuts(_ point: CGPoint, off e: Element, owners: [ObjectIdentifier], frame: (Element) -> CGRect?) -> Bool {
        guard !owners.isEmpty else { return false }
        var ancestor = e.parent
        while let candidate = ancestor {
            ancestor = candidate.parent
            guard owners.contains(ObjectIdentifier(candidate)), let rect = frame(candidate) else { continue }
            if !contains(point, in: rect, radius: candidate.style.cornerRadius) { return true }
        }
        return false
    }

    package static func contains(_ point: CGPoint, in rect: CGRect, radius: CGFloat) -> Bool {
        guard rect.contains(point) else { return false }
        let radius = min(radius, min(rect.width, rect.height) / 2)
        guard radius > 0 else { return true }
        let x = max(rect.minX + radius - point.x, point.x - rect.maxX + radius, 0), y = max(rect.minY + radius - point.y, point.y - rect.maxY + radius, 0)
        return x * x + y * y <= radius * radius
    }
}

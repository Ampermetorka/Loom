import Foundation
import LoomCoreAnimation
import LoomGeometry

public enum LoomAnimatedValue: Equatable {
    case number(CGFloat)
    case point(CGPoint)
    case size(CGSize)
    case rect(CGRect)
    case color(LoomColor)
    case transform(LoomTransform3D)
    case numbers([Double])
    case colors([LoomColor])

    public init?(_ value: Any) {
        if let color = LoomColor.attribute(value) {
            self = .color(color)
            return
        }
        if let list = value as? [Any], !list.isEmpty {
            let colors = list.compactMap(LoomColor.attribute)
            if colors.count == list.count {
                self = .colors(colors)
                return
            }
        }
        switch value {
        case let value as LoomAnimatedValue: self = value
        case let value as CGPoint: self = .point(value)
        case let value as CGSize: self = .size(value)
        case let value as CGRect: self = .rect(value)
        case let value as LoomTransform3D: self = .transform(value)
        case let value as LoomTransform: self = .transform(LoomTransform3D(affine: value))
        case let value as CGFloat: self = .number(value)
        case let value as Double: self = .number(CGFloat(value))
        case let value as Float: self = .number(CGFloat(value))
        case let value as Int: self = .number(CGFloat(value))
        case let value as [Double]: self = .numbers(value)
        case let value as NSNumber: self = .number(CGFloat(value.doubleValue))
        case let value as [NSNumber]: self = .numbers(value.map(\.doubleValue))
        default: return nil
        }
    }

    package func write(to words: inout [UInt64]) {
        func add(_ kind: UInt64, _ numbers: [CGFloat], count: Int? = nil) {
            words.append(kind)
            if let count { words.append(UInt64(count)) }
            words += numbers.map { Double($0).bitPattern }
        }
        switch self {
        case let .number(value): add(0, [value])
        case let .point(value): add(1, [value.x, value.y])
        case let .size(value): add(2, [value.width, value.height])
        case let .rect(value): add(3, [value.origin.x, value.origin.y, value.size.width, value.size.height])
        case let .color(value): add(4, Self.channels(value))
        case let .transform(m): add(5, [m.m11, m.m12, m.m13, m.m14, m.m21, m.m22, m.m23, m.m24, m.m31, m.m32, m.m33, m.m34, m.m41, m.m42, m.m43, m.m44])
        case let .numbers(values): add(6, values.map { CGFloat($0) }, count: values.count)
        case let .colors(values): add(7, values.flatMap(Self.channels), count: values.count)
        }
    }

    package var width: Int {
        switch self {
        case let .numbers(values): return values.count
        case let .colors(values): return values.count * 4
        default: return 16
        }
    }

    package static func channels(_ color: LoomColor) -> [CGFloat] {
        let parts = color.components ?? []
        if parts.count >= 4 { return Array(parts[..<4]) }
        return parts.count == 2 ? [parts[0], parts[0], parts[0], parts[1]] : [0, 0, 0, 0]
    }
}

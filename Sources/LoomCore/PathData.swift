import CLoomBridge
import Foundation
import LoomGeometry

public protocol LoomPathSink: AnyObject {
    func pathMove(_ point: CGPoint)
    func pathLine(_ point: CGPoint)
    func pathCurve(_ point: CGPoint, control1: CGPoint, control2: CGPoint)
    func pathQuad(_ point: CGPoint, control: CGPoint)
    func pathClose()
}

public enum LoomPathData {
    package static func read(_ data: String, target: LoomPathTarget) -> (values: [Double], whole: Bool) {
        let length = data.utf8.count
        guard length <= 64 << 10 else { return ([], false) }
        var values = [Double](repeating: 0, count: min(256 * 7, max(64, length)))
        var size = loom_path_data(data, length, target, &values, values.count)
        if size.length > values.count {
            values = [Double](repeating: 0, count: size.length)
            size = loom_path_data(data, length, target, &values, values.count)
        }
        values.removeSubrange(size.length...)
        return (values, size.whole)
    }

    public static func parse(_ data: String, into path: LoomPathSink) -> Bool {
        steps(data, into: path) != nil
    }

    package static func steps(_ data: String, into path: LoomPathSink? = nil) -> [LoomSelectionShapeModel.Step]? {
        var target = LoomPathTarget()
        if path == nil { target.kind = UInt32(LOOM_PATH_CUBICS) }
        let (values, whole) = read(data, target: target)
        var steps: [LoomSelectionShapeModel.Step] = []
        var index = 0
        func point(_ offset: Int) -> CGPoint { CGPoint(x: values[index + offset], y: values[index + offset + 1]) }
        while index < values.count {
            switch values[index] {
            case 0:
                if let path { path.pathMove(point(1)) } else { steps.append(.move(point(1))) }
                index += 3
            case 1:
                if let path { path.pathLine(point(1)) } else { steps.append(.line(point(1))) }
                index += 3
            case 2:
                path?.pathQuad(point(3), control: point(1))
                index += 5
            case 3:
                if let path { path.pathCurve(point(5), control1: point(1), control2: point(3)) }
                else { steps.append(.curve(point(1), point(3), point(5))) }
                index += 7
            default:
                if let path { path.pathClose() } else { steps.append(.close) }
                index += 1
            }
        }
        return whole ? steps : nil
    }
}

public enum LoomPathPlacement {
    public static func fit(_ box: CGRect, in size: CGSize) -> CGAffineTransform {
        guard box.width > 0 || box.height > 0, size.width > 0, size.height > 0 else { return .identity }
        let k = min(box.width > 0 ? size.width / box.width : .infinity, box.height > 0 ? size.height / box.height : .infinity)
        return CGAffineTransform(translationX: (size.width - box.width * k) / 2, y: (size.height - box.height * k) / 2)
            .scaledBy(x: k, y: k)
            .translatedBy(x: -box.minX, y: -box.minY)
    }

    public static func transform(boundingBox: CGRect, in size: CGSize, contentMode: String) -> CGAffineTransform {
        contentMode == "original" ? .identity : fit(boundingBox, in: size)
    }
}

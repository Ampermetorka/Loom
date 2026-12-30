import CLoomBridge
import Foundation

public struct LoomStepOption: Equatable {
    public let title: String
    public let image: String
    public let label: String

    public static func read(_ steps: Value) -> [LoomStepOption] {
        (steps.asList ?? []).map { step in
            guard case let .record(fields) = step else { return LoomStepOption(title: step.text, image: "", label: step.text) }
            let title = fields["title"]?.text ?? ""
            return LoomStepOption(title: title, image: fields["image"]?.text ?? "", label: fields["label"]?.text ?? title)
        }
    }

    public static func markers(_ value: Value) -> [CGFloat] {
        guard let list = value.asList, list.count == 2, let low = list[0].asDouble, let high = list[1].asDouble else { return [] }
        return [CGFloat(low), CGFloat(high)]
    }
}

public struct LoomStepSliderGeometry {
    static func rect(_ r: LoomControlRect) -> CGRect { CGRect(x: r.x, y: r.y, width: r.width, height: r.height) }

    public static func index(of value: Double, count: Int) -> Int { loom_step_index(value, count) }
}

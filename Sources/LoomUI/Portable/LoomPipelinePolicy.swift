import Foundation
import LoomCore

enum LoomPipelinePolicy {
    static func usesFractionalFrames(requested: Bool, document: Document) -> Bool {
        requested || document.usesFractionalFrames
    }

    static func textPreparationPlan(alreadyStarted: Bool, document: Document) -> Bool? {
        guard !alreadyStarted, document.has(.text) else { return nil }
        return document.hasStyledText
    }

    static func shouldUpdateScale(current: CGFloat, next: CGFloat) -> Bool { current != next }
}

enum LoomPipelineMediaNotification {
    static func changedDataID(hasHostedLayers: Bool, userInfoValue: @autoclosure () -> Any?) -> String? {
        hasHostedLayers ? userInfoValue() as? String : nil
    }
}

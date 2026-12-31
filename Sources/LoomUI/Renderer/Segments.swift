import Foundation
import LoomCore

extension Element {
    var segmentBackdrop: Value {
        guard style.backdrop != .null, GlassSetting.active == .flat else { return style.backdrop }
        return style.desktopBackdrop
    }

    var glassBackdrop: Value {
        guard kind == .segments else { return style.backdrop }
        let value = segmentBackdrop
        let keepsPlate = value == .null && (GlassSetting.active == .flat || !style.pathData.isEmpty)
        return keepsPlate ? .null : LoomSegmentsGeometry.glass(value)
    }
}

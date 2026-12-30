import Foundation
import LoomCore

enum Flattener {
    static func hasFlatKinds(_ e: Element) -> Bool {
        let known = e.flatKinds
        if known != 0 { return known == 1 }
        let flat: Bool
        switch e.kind {
        case .forEach where e.style.onMove != nil: flat = false
        case .glassWave, .toggle, .slider, .stepSlider, .segments, .media, .textField, .spinner, .scroll, .hscroll, .list, .hlist,
             .progress, .radialProgress, .infiniteProgress, .voiceBlob, .pieChart, .searchField, .tokenField, .fireTimer,
             .timePicker, .colorPicker, .codeField, .keyEntry, .chart, .chartPreview, .chartLegend: flat = false
        default: flat = e.children.allSatisfy(hasFlatKinds)
        }
        e.flatKinds = flat ? 1 : 2
        return flat
    }
}

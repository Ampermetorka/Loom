import Foundation
import LoomCompiler
import LoomCore
@_spi(LoomTools) import LoomUI

extension LoomDeveloperTools {
    func benchSnapshots(_ document: Document, scenario: LoomScenario, id: String, into folder: URL) throws {
        var scenario = scenario
        for dark in [false, true] {
            scenario.theme = dark ? "dark" : "light"
            let file = folder.appendingPathComponent("\(id)-\(dark ? "night" : "day").png")
            _ = try autoreleasepool { try shotSummary(document, scenario: scenario, name: "default", dark: dark, to: file) }
        }
    }
}

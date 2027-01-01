import Foundation
import LoomCompiler
@_spi(LoomTools) import LoomCore
@_spi(LoomDesktop) @testable import LoomTools
import XCTest

final class ScreenBudgetPortableTests: XCTestCase {
    func testMeasureBudgetClampsRepetitionsScrollsAndHandlesUpdateAndReopen() throws {
        let document = try LoomCompiler.compile(#"""
        state title = "Initial"
        VStack {
            Text(title)
            ScrollView {
                VStack { for i in range(0, 20) key i { Text("Row \(i)").frame(height: 30) } }
            }.frame(height: 80)
        }
        """#)
        var scenario = LoomScenario()
        scenario.update = ["title": .string("Updated")]
        let withUpdate = try LoomDeveloperTools.measureBudget(document, file: nil, scenario: scenario, repetitions: 0, prepareMs: { _ in 4.5 }) {
            try StubTestScreen(document, scenario: scenario)
        }
        XCTAssertEqual(withUpdate["samples"] as? Int, 1)
        XCTAssertEqual(withUpdate["scroll"] as? Bool, true)
        XCTAssertEqual(withUpdate["switch"] as? String, "mock update")
        let measured = try XCTUnwrap(withUpdate["measured"] as? [String: Double])
        XCTAssertEqual(measured["prepareMs"], 4.5)
        XCTAssertGreaterThanOrEqual(measured["cpuMs"] ?? -1, 0)

        let reopen = try LoomDeveloperTools.measureBudget(document, file: nil, scenario: LoomScenario(), repetitions: 1, prepareMs: { _ in 1.0 }) {
            try StubTestScreen(document, scenario: LoomScenario())
        }
        XCTAssertEqual(reopen["switch"] as? String, "reopen")
    }
}

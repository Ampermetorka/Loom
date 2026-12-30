import XCTest
@testable import LoomCore

final class ChartAppearanceTests: XCTestCase {
    func testASeriesTakesItsDarkColorThenItsColorThenTheList() {
        func ink(_ color: ColorRef?, _ darkColor: ColorRef?, at index: Int = 1, dark: Bool) -> String {
            let series = ChartSeries(id: "a", name: "A", color: color, darkColor: darkColor, values: [])
            return ChartColors.ink(of: series, at: index, dark: dark, resolve: { ref -> String? in
                guard case let .token(name) = ref, name != "unknown" else { return nil }
                return name
            }, tint: { String($0.rgb, radix: 16) })
        }
        XCTAssertEqual(ink(.token("day"), .token("night"), dark: false), "day")
        XCTAssertEqual(ink(.token("day"), .token("night"), dark: true), "night")
        XCTAssertEqual(ink(.token("day"), nil, dark: true), "day")
        XCTAssertEqual(ink(.token("day"), .token("unknown"), dark: true), "day")
        XCTAssertEqual(ink(nil, .token("night"), dark: false), "f34c44")
        XCTAssertEqual(ink(.token("unknown"), nil, dark: true), "f34c44")
        XCTAssertEqual(ink(nil, nil, at: 8, dark: true), "3497ed")
    }
}

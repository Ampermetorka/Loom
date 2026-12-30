@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class FontFeatureTests: TypesetterTestCase {
    private func shot(_ body: String) throws -> Data {
        return try pictureData(body, CGSize(width: 80, height: 40))
    }

    func testTextIsMeasuredWithTheFeaturesOfItsFont() throws {
        func width(_ features: String?) -> Double {
            let face = type.palette.face(FontSpec(size: 20, features: features))
            return Double(type.block(.init(spans: [Span(text: "1234567890", face: face)], width: .infinity)).size.width)
        }
        XCTAssertLessThan(width("sups"), width(nil) - 10)
        XCTAssertEqual(width("none"), width(nil))
    }

    func testMediumTextIsWiderThanRegularAndNarrowerThanSemibold() throws {
        #if os(Linux)
        for text in ["Settings and Privacy", "\u{41d}\u{430}\u{441}\u{442}\u{440}\u{43e}\u{439}\u{43a}\u{438}"] {
            func width(_ weight: String) -> Double {
                let face = type.palette.face(FontSpec(size: 40, weight: weight))
                return Double(type.block(.init(spans: [Span(text: text, face: face)], width: .infinity)).size.width)
            }
            XCTAssertGreaterThan(width("medium"), width("regular") + 0.5, text)
            XCTAssertLessThan(width("medium"), width("semibold") - 0.5, text)
        }
        #else
        throw XCTSkip("the fonts of the system have their own widths")
        #endif
    }

    func testAViewDrawsTheFeaturesItInherits() throws {
        let raised = try shot("VStack { Text(\"1234\") }.fontFeatures([\"sups\"])")
        XCTAssertEqual(raised, try shot("VStack { Text(\"1234\").fontFeatures([\"none\", \"sups\"]) }"))
        XCTAssertNotEqual(raised, try shot("VStack { Text(\"1234\") }"))
    }
}

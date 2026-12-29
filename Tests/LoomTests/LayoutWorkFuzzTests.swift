import XCTest

final class LayoutWorkFuzzTests: XCTestCase {
    typealias Fuzz = RelayoutFuzzTests

    static func firstDifference(_ x: Fuzz.Shot, _ y: Fuzz.Shot) -> String {
        var at = 0
        while at < min(x.frames.count, y.frames.count), x.frames[at] == y.frames[at] { at += 1 }
        return "element \(at) \(at < x.frames.count ? "\(x.frames[at])" : "-") vs \(at < y.frames.count ? "\(y.frames[at])" : "-"); content \(x.content) vs \(y.content)"
    }
}

import Foundation
import LoomApp; import LoomCore

public struct LoomTextFindProjection {
    public var localize: ((String, [Value]) -> String?)?
    public var evaluate: ((String, [Value]) -> Value?)?
    public var image: ((String) -> LoomPixelImage?)?

    public init(localize: ((String, [Value]) -> String?)? = nil, evaluate: ((String, [Value]) -> Value?)? = nil, image: ((String) -> LoomPixelImage?)? = nil) {
        (self.localize, self.evaluate, self.image) = (localize, evaluate, image)
    }
}

final class LoomFindProjectionEnvironment: LoomFindEnvironment {
    let functions: [String], projection: LoomTextFindProjection, loomLocale: Locale, loomTimeZone: TimeZone
    var unsupported = false

    init(functions: [String], projection: LoomTextFindProjection, live: LoomEnvironment?) {
        (self.functions, self.projection) = (functions, projection)
        loomLocale = live?.loomLocale ?? LoomEnvironmentDefaults.locale
        loomTimeZone = live?.loomTimeZone ?? LoomEnvironmentDefaults.timeZone
    }

    func takeRefusal() -> Bool { defer { unsupported = false }; return unsupported }

    func localized(_ key: String) -> String { formatted(key, []) ?? key }

    func formatted(_ key: String, _ args: [Value]) -> String? {
        if let result = projection.localize?(key, args) { return result }
        unsupported = true
        return nil
    }

    func imageSize(_ name: String) -> CGSize? {
        unsupported = true
        return nil
    }

    func host(_ index: Int32, _ args: [Value]) -> Value {
        guard functions.indices.contains(Int(index)), let result = projection.evaluate?(functions[Int(index)], args) else { unsupported = true; return .null }
        return result
    }
}

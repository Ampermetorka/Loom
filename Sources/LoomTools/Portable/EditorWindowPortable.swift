import CLoomBridge
import LoomBridge
import Foundation
import LoomCore

extension Value {
    var literal: String {
        let input = LoomRustPacket(self).bytes
        let bytes = try? loom_code_literal(UInt64(Int.max), input, input.count).bytes()
        return String(decoding: bytes ?? [], as: UTF8.self)
    }
}

public enum EditorDesignPalette {
    public struct ColorValue: Equatable, Sendable, Decodable {
        public let hex: UInt32
        public let alpha: Double

        public init(_ hex: UInt32, alpha: Double = 1) {
            self.hex = hex
            self.alpha = alpha
        }
    }

    private static let dayChrome = chrome(false)
    private static let nightChrome = chrome(true)

    private static func chrome(_ dark: Bool) -> [String: ColorValue] {
        guard let bytes = try? loom_code_chrome(dark).bytes() else { return [:] }
        return (try? JSONDecoder().decode([String: ColorValue].self, from: Data(bytes))) ?? [:]
    }

    private static func color(_ name: String, _ dark: Bool) -> ColorValue { chromeColors(dark: dark)[name] ?? ColorValue(0) }

    public static func canvasBackground(dark: Bool) -> ColorValue { color("groupedBackground", dark) }

    public static func chromeColors(dark: Bool) -> [String: ColorValue] { dark ? nightChrome : dayChrome }
}

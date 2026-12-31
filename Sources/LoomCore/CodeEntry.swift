import Foundation

public struct LoomCodeCells: Equatable {
    public static let side: CGFloat = 40
    public static let gap: CGFloat = 8
    public static let inset: CGFloat = 10

    public let count: Int
    public let origin: CGPoint

    public init(count: Int, in size: CGSize) {
        let n = CGFloat(count)
        let width = n * Self.side + max(0, n - 1) * Self.gap + Self.inset * 2
        self.count = count
        origin = CGPoint(x: ((size.width - width) / 2).rounded() + Self.inset, y: ((size.height - Self.side) / 2).rounded())
    }

    public func frame(_ index: Int) -> CGRect {
        CGRect(x: origin.x + CGFloat(index) * (Self.side + Self.gap), y: origin.y, width: Self.side, height: Self.side)
    }

    public func index(at point: CGPoint) -> Int? { (0..<count).first { frame($0).contains(point) } }
}

public struct LoomCodeEntry: Equatable {
    public static func digits(in text: String) -> [Int] {
        text.compactMap { $0.unicodeScalars.first?.properties.generalCategory == .decimalNumber ? $0.wholeNumberValue : nil }
    }

    public static func sanitized(_ text: String, limit: Int) -> String {
        digits(in: text).prefix(max(0, limit)).map(String.init).joined()
    }
}

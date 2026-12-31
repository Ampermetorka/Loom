import CLoomBridge
import Foundation

public struct PreviewSheetLayout {
    public struct Pixels: Equatable {
        public let width: Int
        public let height: Int
        public var count: Int { width * height }

        public init(width: Int, height: Int) {
            self.width = width
            self.height = height
        }
    }

    public let width: Int
    public let height: Int
    private let cells: [LoomCodeCell]

    public init?(_ tiles: [Pixels]) {
        guard !tiles.isEmpty else { return nil }
        var cells = tiles.map { LoomCodeCell(width: Int64($0.width), height: Int64($0.height), label: .init(), picture: .init(), topDownLabel: .init(), topDownPicture: .init()) }
        let count = cells.count
        let grid = loom_code_sheet(&cells, count)
        guard grid.width > 0 else { return nil }
        width = Int(grid.width)
        height = Int(grid.height)
        self.cells = cells
    }

    public func label(_ index: Int) -> CGRect { cells[index].label.rect }
    public func picture(_ index: Int) -> CGRect { cells[index].picture.rect }
    public func topDownLabel(_ index: Int) -> CGRect { cells[index].topDownLabel.rect }
    public func topDownPicture(_ index: Int) -> CGRect { cells[index].topDownPicture.rect }

    public static func fits(_ size: CGSize, scale: CGFloat, after tiles: [Pixels]) -> Bool {
        let area = Double(size.width) * Double(size.height) * Double(scale) * Double(scale), used = Int64(tiles.reduce(0) { $0 + $1.count })
        return area.isFinite && area > 0 && area <= Double(used < 16_000_000 - Int64.max ? .max : 16_000_000 - used)
    }
}

extension LoomCodeFrame {
    var rect: CGRect { CGRect(x: x, y: y, width: width, height: height) }
}

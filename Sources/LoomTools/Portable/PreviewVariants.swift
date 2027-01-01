import Foundation
@_spi(LoomTools) import LoomUI

public struct LoomPreviewSkin {
    public let prelude: String
    public let style: (LoomUIContext) -> LoomUIContext
    public init(prelude: String, style: @escaping (LoomUIContext) -> LoomUIContext) {
        self.prelude = prelude
        self.style = style
    }
}

public struct LoomPreviewSheet {
    public typealias Row = [String: Any]
    public struct Candidate {
        public let source: String
        public let skin: String
        public let scenario: LoomScenario
        public let label: String
        public let scale: CGFloat
    }

    public static func candidates(_ variants: [Row], source: String, scenarios: LoomScenarioFile?, skins: [String],
                                  edit: ([Row], String) throws -> String) throws -> [Candidate] {
        struct Tile: Decodable {
            let row: Int
            let skin, theme, label: String
            let width, height: Double?
            let scale: Double
        }
        guard JSONSerialization.isValidJSONObject(variants) else { throw LoomToolError("Expected a JSON array of preview variants") }
        var request: Row = ["variants": variants, "skins": skins]
        request["scenarios"] = scenarios?.previewSettings
        let data = try LoomToolRequest.run("sheet", request)
        var sources: [Int: String] = [:]
        return try JSONDecoder().decode([Tile].self, from: data).map { tile in
            let item = variants[tile.row]
            if sources[tile.row] == nil, let changes = item["edits"] as? [Row] { sources[tile.row] = try edit(changes, source) }
            var scenario = try scenarios?.resolve(item["scenario"] as? String) ?? LoomScenario()
            scenario.width = tile.width
            scenario.height = tile.height
            scenario.theme = tile.theme
            return Candidate(source: sources[tile.row] ?? source, skin: tile.skin, scenario: scenario, label: tile.label, scale: tile.scale)
        }
    }

    public static func tileLabel(for candidate: Candidate, size: CGSize) -> String {
        candidate.label + " · \(Int(size.width))×\(Int(size.height)) @\(candidate.scale)x"
    }

    public static func variantReports(for tiles: [(label: String, rows: [Row])]) -> [Row] {
        guard let first = tiles.first else { return [] }
        return tiles.enumerated().map { index, tile in
            ["label": tile.label, "changes": index == 0 ? [] : LoomElementDiff.compare(first.rows, tile.rows, limit: 25)]
        }
    }

    public struct Pixels: Equatable {
        public let width: Int, height: Int
        public init(width: Int, height: Int) { (self.width, self.height) = (width, height) }
    }

    public struct Layout: Decodable {
        private struct Cell: Decodable { let label, picture: [Double] }
        public let width: Int, height: Int
        private let cells: [Cell]
        public func label(_ index: Int) -> CGRect { rect(cells[index].label) }
        public func picture(_ index: Int) -> CGRect { rect(cells[index].picture) }
        private func rect(_ values: [Double]) -> CGRect {
            values.count == 4 ? CGRect(x: values[0], y: values[1], width: values[2], height: values[3]) : .zero
        }
    }

    public static func fits(_ size: CGSize, scale: CGFloat, after tiles: [Pixels]) -> Bool {
        let width = Double(size.width), height = Double(size.height), scale = Double(scale)
        guard width.isFinite, height.isFinite, scale.isFinite else { return false }
        let request: Row = ["action": "fits", "width": width, "height": height, "scale": scale, "tiles": tiles.map { [$0.width, $0.height] }]
        return (try? JSONDecoder().decode(Bool.self, from: LoomToolRequest.run("sheet", request))) == true
    }

    @_spi(LoomDesktop) public struct CapturedTile<Image> {
        public let image: Image
        public let pixels: Pixels
        public let label: String
        public let rows: [Row]

        public init(image: Image, pixels: Pixels, label: String, rows: [Row]) {
            (self.image, self.pixels, self.label, self.rows) = (image, pixels, label, rows)
        }
    }

    @_spi(LoomDesktop) public static func assemble<Image>(
        _ candidates: [Candidate],
        output: URL? = nil,
        capture: (Int, Candidate, [Pixels]) throws -> CapturedTile<Image>,
        compose: ([CapturedTile<Image>], Layout) throws -> Data?
    ) throws -> Row {
        var tiles = [CapturedTile<Image>]()
        for (index, candidate) in candidates.enumerated() {
            tiles.append(try autoreleasepool { try capture(index, candidate, tiles.map(\.pixels)) })
        }
        let layout = try JSONDecoder().decode(Layout.self, from: LoomToolRequest.run("sheet", ["action": "layout", "tiles": tiles.map { [$0.pixels.width, $0.pixels.height] }]))
        guard let pngData = try compose(tiles, layout), !pngData.isEmpty else {
            throw LoomToolError("Failed to encode the contact sheet")
        }
        return try reply(reports: variantReports(for: tiles.map { ($0.label, $0.rows) }), layout: layout, output: output, pngData: pngData)
    }

    public static func reply(reports: [Row], layout: Layout, output: URL?, pngData: Data) throws -> Row {
        var result: Row = ["variants": reports, "width": layout.width, "height": layout.height]
        if let output {
            try pngData.write(to: output, options: .atomic)
            result["png"] = output.path
        } else {
            guard pngData.count <= 2 << 20 else { throw LoomToolError("Reduce the preview size or number of variants") }
            result["images"] = [["base64": pngData.base64EncodedString()]]
        }
        return result
    }
}

import Foundation

public struct LoomDropContents: Equatable {
    public let kinds: UInt8
    public let files: [String]
    public let text: String
    public let board: String

    public init(kinds: UInt8, files: [String] = [], text: String = "", board: String = "") {
        self.kinds = kinds
        self.files = files
        self.text = text
        self.board = board
    }

    public init(files: [String], hasImage: Bool, text: String?, board: String) {
        var kinds: UInt8 = 0
        if !files.isEmpty { kinds |= DropKinds.files }
        if hasImage { kinds |= DropKinds.image }
        if text != nil { kinds |= DropKinds.text }
        self.init(kinds: kinds, files: files, text: text ?? "", board: board)
    }
}

extension Element {
    package func takesDrop(of kinds: UInt8) -> Bool {
        (style.onDrop != nil || style.onDropHover != nil) && !style.disabled && style.dropKinds & kinds != 0
    }
}

public struct LoomDropShieldPlan {
    public private(set) var kinds: UInt8 = 0
    private var union = CGRect.null

    public init() {}

    public static func covers(_ element: Element, isShown: Bool) -> Bool {
        let style = element.style
        return isShown && (style.onDrop != nil || style.onDropHover != nil) && !style.disabled && !style.hidden
    }

    public mutating func cover(_ frame: CGRect, kinds: UInt8) {
        union = union.union(frame)
        self.kinds |= kinds
    }

    public func area(in bounds: CGRect) -> CGRect? {
        let area = union.intersection(bounds)
        return area.isNull || area.isEmpty ? nil : area
    }
}

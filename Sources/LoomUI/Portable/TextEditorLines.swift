import CLoomBridge
import Foundation
import LoomBridge
import LoomCore
import LoomGeometry

public struct LoomEditorLineRules {
    public var line: (_ proposed: CGRect, _ character: Int) -> CGRect
    public var before: (_ character: Int) -> CGFloat
    public var after: (_ character: Int) -> CGFloat

    public init(line: @escaping (_ proposed: CGRect, _ character: Int) -> CGRect, before: @escaping (_ character: Int) -> CGFloat, after: @escaping (_ character: Int) -> CGFloat) {
        (self.line, self.before, self.after) = (line, before, after)
    }
}

struct TextEditorSegment {
    let row: NSRange
    let line: CGRect
    let used: CGRect
    let baseline: CGFloat
    let range: NSRange
    let bounds: CGRect
    let turned: [NSRange]
    let words: [(range: NSRange, x: CGFloat)]

    var box: CGRect { CGRect(x: bounds.minX, y: line.minY, width: bounds.width, height: line.height) }

    init?(_ reader: inout LoomRustReader, whole: Bool) {
        guard let row = reader.range(), let line = reader.rect(), let used = reader.rect(), let baseline = reader.double(), let range = reader.range(),
              let x = reader.double(), let width = reader.double(), let turned = reader.items(minimum: 8, { $0.range() }),
              let words = whole ? reader.items(minimum: 16, { reader -> (NSRange, CGFloat)? in
                  guard let range = reader.range(), let x = reader.double() else { return nil }
                  return (range, CGFloat(x))
              }) : [] else { return nil }
        self.words = words
        (self.row, self.line, self.used, self.baseline, self.range, self.turned) = (row, line, used, CGFloat(baseline), range, turned)
        bounds = CGRect(x: CGFloat(x), y: used.minY, width: CGFloat(width), height: used.height)
    }
}

struct TextEditorPlaces {
    var caret = CGRect.zero
    var isSoftStart = false
    var stem = CGRect.zero
    var segments: [TextEditorSegment] = []
    var bands: [CGRect] = []
}

struct TextEditorHit {
    var index = 0
    var character = 0
    var letter = 0
    var nearest = 0
    var isUpstream = false
}

struct TextEditorPose {
    var anchor: Int
    var head: Int
    var isUpstream = false
    var goal: CGPoint?
}

enum TextEditorWords {
    case cuts([Int])
    case edges(NSRange)
}

struct TextEditorAttachment {
    let value: AnyObject
    let text: String
    let box: InlineAttachmentBox
    let range: NSRange
}

enum TextEditorUnderline {
    case marked
    case clause
}

struct TextEditorGiven {
    struct Line {
        struct Cell {
            var range: NSRange
            var minX: CGFloat
            var maxX: CGFloat
            var isRightToLeft: Bool
        }

        var range: NSRange
        var rect: CGRect
        var used: CGRect
        var baseline: CGFloat
        var cells: [Cell]
        var carets: [(index: Int, x: CGFloat)] = []
        var turned: [NSRange] = []
    }

    var used: CGRect
    var extra: CGRect
    var lines: [Line]
    var heights: CGPoint
}

class TextEditorLines {
    static let unlimited: CGFloat = 10_000_000
    static let lineBreaks = CharacterSet(charactersIn: "\n\u{B}\u{C}\r\u{85}\u{2028}\u{2029}")

    private struct Style: Equatable {
        var font: Int
        var kern: CGFloat
        var paragraph: TextEditorParagraphStyle
        var box: InlineAttachmentBox?
        var color: LoomColor?
        var underline = false
        var strike = false
    }

    private struct Room: Equatable {
        var x: CGFloat
        var width: CGFloat
    }

    private struct Spot: Hashable {
        var at: Int
        var height: CGFloat
    }

    private typealias Rooms = (low: [Int: Room], tall: [Spot: Room])

    private struct Place: Hashable {
        var range: NSRange
        var upstream: Bool
    }

    let storage: NSMutableAttributedString
    var onEdit: ((_ range: NSRange, _ delta: Int, _ characters: Bool, _ attributes: Bool) -> Void)?
    var system = LoomSystem.current
    private(set) var underlines = TextEditorMarks<TextEditorUnderline>()
    private(set) var inks = TextEditorMarks<LoomColor>()
    private var spelling = TextEditorMarks<LoomTextCheckingSession.Mark>()
    private(set) var editor: LoomBridgeObject?
    private var edit: (start: Int, old: Int, new: Int)?
    private var isStale = true
    private var changesItself = false
    private var typing = (font: LoomFont.systemFont(ofSize: LoomFont.systemFontSize), plain: LoomFont.systemFont(ofSize: LoomFont.systemFontSize), paragraph: TextEditorParagraphStyle(), caret: CGFloat(1))
    private var laid = (used: CGRect.null, ending: CGRect.zero, height: CGFloat(0), items: [(at: Int, line: CGRect, glyph: CGPoint)]())
    private var places: [Place: TextEditorPlaces] = [:]

    init(storage: NSMutableAttributedString, width: CGFloat = 0, padding: CGFloat = 0) {
        (self.storage, self.width, self.padding) = (storage, width, padding)
        if storage.length > 0 { edit = (0, 0, storage.length) }
    }

    convenience init(width: CGFloat = 0, padding: CGFloat = 0) {
        let storage = TextEditorStorage.empty()
        self.init(storage: storage, width: width, padding: padding)
        storage.onChange = { [weak self] in self?.follow($0, length: $1, characters: $2) }
    }

    var width: CGFloat { didSet { if width != oldValue { invalidate() } } }
    var padding: CGFloat { didSet { if padding != oldValue { invalidate() } } }
    var isOneLine = false { didSet { if isOneLine != oldValue { invalidate() } } }
    var rules: LoomEditorLineRules? { didSet { invalidate() } }

    func invalidate() { isStale = true }

    func type(_ typed: [NSAttributedString.Key: Any], defaults: [NSAttributedString.Key: Any], caret: CGFloat) {
        let system = LoomFont.systemFont(ofSize: LoomFont.systemFontSize), paragraph = TextEditorParagraphStyle(typed[.paragraphStyle])
        let font = LoomFont.attribute(typed[.font]) ?? system, plain = LoomFont.attribute(defaults[.font]) ?? system
        guard font != typing.font || plain != typing.plain || paragraph != typing.paragraph || caret != typing.caret else { return }
        typing = (font, plain, paragraph, caret)
        invalidate()
    }

    var typingFonts: (typed: LoomFont, plain: LoomFont) { (typing.font, typing.plain) }

    func given() -> TextEditorGiven? { nil }

    func noteEdit(_ range: NSRange, length: Int) {
        isStale = true
        guard let known = edit else { return edit = (range.location, range.length, length) }
        let start = min(known.start, range.location), end = max(known.start + known.new, NSMaxRange(range))
        edit = (start, known.old + known.start - start + end - known.start - known.new, end + length - range.length - start)
    }

    private func follow(_ range: NSRange, length: Int, characters: Bool) {
        guard !changesItself else { return }
        if characters { return edited(range, length: length) }
        noteEdit(range, length: range.length)
        onEdit?(range, 0, false, true)
    }

    private func edited(_ range: NSRange, length: Int) {
        noteEdit(range, length: length)
        spelling.edit(range, length: length)
        underlines.edit(range, length: length)
        inks.edit(range, length: length)
        onEdit?(NSRange(location: range.location, length: length), length - range.length, true, true)
    }

    func replace(_ range: NSRange, with text: NSAttributedString) {
        changesItself = true
        storage.replaceExactly(in: range, with: text.storable)
        changesItself = false
        edited(range, length: text.length)
    }

    func setText(_ text: NSAttributedString) { replace(NSRange(location: 0, length: storage.length), with: text) }

    var text: NSAttributedString { storage }
    var characters: NSString { storage.mutableString }
    var whole: NSRange { NSRange(location: 0, length: storage.length) }

    var endsWithBreak: Bool {
        let length = storage.length
        return length > 0 && Unicode.Scalar(characters.character(at: length - 1)).map(Self.lineBreaks.contains) == true
    }

    private func ask(_ call: (UInt64) -> LoomBridgeAnswer) -> LoomRustReader? {
        guard let editor, let bytes = try? editor.use(call).bytes() else { return nil }
        return LoomRustReader(bytes)
    }

    private func settle() {
        guard isStale else { return }
        isStale = false
        places = [:]
        if !isKnownUniquelyReferenced(&editor) {
            editor = try? LoomBridgeObject(loom_editor_open(0, [0], 0))
            edit = (0, 0, storage.length)
        }
        let known = edit
        var change = known ?? (0, 0, 0)
        edit = nil
        let length = storage.length, end = change.start + change.new
        if change.new > 0, end < length, storage.attribute(.font, at: end, effectiveRange: nil) == nil {
            var run = NSRange()
            _ = storage.attribute(.font, at: end, longestEffectiveRange: &run, in: NSRange(location: end, length: length - end))
            (change.old, change.new) = (change.old + run.length, change.new + run.length)
        }
        var rooms = rules.map(rooms), isRefused = true
        repeat {
            let packet = self.packet(change, rooms)
            guard var reader = ask({ loom_editor_lay($0, packet.bytes, packet.bytes.count) }) else { return edit = isRefused ? known : nil }
            isRefused = false
            change = (0, 0, 0)
            read(&reader)
            guard learn(&reader, &rooms) else { return }
        } while true
    }

    private func read(_ reader: inout LoomRustReader) {
        laid.used = (reader.some { $0.rect() } ?? nil) ?? .null
        laid.ending = reader.rect() ?? .zero
        laid.height = CGFloat(reader.double() ?? 0)
        laid.items = reader.items(minimum: 52) { reader in
            guard let at = reader.count(), let line = reader.rect(), let glyph = reader.point() else { return nil }
            return (at, line, glyph)
        } ?? []
    }

    private func room(_ rules: LoomEditorLineRules, at character: Int, height: CGFloat = 0) -> Room {
        let line = rules.line(CGRect(x: 0, y: 0, width: width > 0 ? width : Self.unlimited, height: height), character)
        return Room(x: TextEditorPacket.finite(line.minX), width: TextEditorPacket.finite(line.width))
    }

    private func rooms(_ rules: LoomEditorLineRules) -> Rooms {
        let length = storage.length
        var starts: Set<Int> = [0, length], location = 0
        while location < length {
            var next = 0
            characters.getParagraphStart(nil, end: &next, contentsEnd: nil, for: NSRange(location: location, length: 0))
            starts.formUnion([location, min(length, location + 1)])
            location = next
        }
        if length > 0 { storage.enumerateAttributes(in: whole, options: []) { _, part, _ in starts.formUnion([part.location, min(length, part.location + 1)]) } }
        return (Dictionary(uniqueKeysWithValues: starts.map { ($0, room(rules, at: $0)) }), [:])
    }

    private func learn(_ reader: inout LoomRustReader, _ rooms: inout Rooms?) -> Bool {
        guard let rules, var known = rooms else { return false }
        let lines = reader.items(minimum: 44) { reader -> (at: Int, low: Room, spot: Spot, tall: Room)? in
            guard let at = reader.count(), let x = reader.double(), let width = reader.double(), let height = reader.double(),
                  let tallX = reader.double(), let tallWidth = reader.double() else { return nil }
            return (at, Room(x: CGFloat(x), width: CGFloat(width)), Spot(at: at, height: CGFloat(height)), Room(x: CGFloat(tallX), width: CGFloat(tallWidth)))
        } ?? []
        var isChanged = false
        for line in lines {
            if known.low[line.at] == nil {
                let low = room(rules, at: line.at)
                if low != line.low {
                    known.low[line.at] = low
                    isChanged = true
                    continue
                }
            }
            guard known.tall[line.spot] == nil else { continue }
            let tall = room(rules, at: line.at, height: line.spot.height)
            guard tall != line.tall else { continue }
            known.tall[line.spot] = tall
            isChanged = true
        }
        rooms = known
        return isChanged
    }

    private func packet(_ change: (start: Int, old: Int, new: Int), _ rooms: Rooms?) -> TextEditorPacket {
        let range = NSRange(location: change.start, length: change.new)
        var fonts: [LoomFont] = [], styles: [Style] = [], runs: [(length: Int, style: Int)] = []
        func index(_ font: LoomFont) -> Int {
            if let known = fonts.lastIndex(of: font) { return known }
            fonts.append(font)
            return fonts.count - 1
        }
        func index(_ style: Style) -> Int {
            if let known = styles.lastIndex(of: style) { return known }
            styles.append(style)
            return styles.count - 1
        }
        var units = [UInt16](repeating: 0, count: range.length)
        if range.length > 0 {
            characters.getCharacters(&units, range: range)
            var last = range.location > 0 ? LoomFont.attribute(storage.attribute(.font, at: range.location - 1, effectiveRange: nil)) : nil
            storage.enumerateAttributes(in: range, options: []) { fields, part, _ in
                let font = LoomFont.attribute(fields[.font]) ?? last ?? .systemFont(ofSize: 12)
                last = font
                let box = (fields[.attachment] as? TextEditorInlineItem)?.box(in: fields)
                runs.append((part.length, index(Style(font: index(font), kern: Self.number(fields[.kern]), paragraph: TextEditorParagraphStyle(fields[.paragraphStyle]), box: box,
                    color: LoomTypesetter.color(fields[.foregroundColor]), underline: Self.number(fields[.underlineStyle]) != 0, strike: Self.number(fields[.strikethroughStyle]) != 0))))
            }
        }
        let unstyled = index(LoomFont.named("Helvetica", size: 12) ?? .systemFont(ofSize: 12)), plain = index(typing.plain)
        let typed = index(Style(font: index(typing.font), kern: 0, paragraph: typing.paragraph))
        let given = given()
        var packet = TextEditorPacket()
        packet.range(NSRange(location: change.start, length: change.old))
        packet.units(units)
        packet.list(fonts) { $0.font($1) }
        packet.list(styles) { packet, style in
            packet.count(style.font)
            packet.number(style.kern)
            packet.some(style.color?.srgbComponents) { packet, rgba in
                for index in 0..<4 { packet.number(CGFloat(min(1, max(0, rgba[index])))) }
            }
            packet.flag(style.underline)
            packet.flag(style.strike)
            packet.paragraph(style.paragraph)
            packet.some(style.box) { $0.numbers($1.size.width, $1.size.height, $1.baselineOffset) }
        }
        packet.list(runs) { packet, run in
            packet.count(run.length)
            packet.count(run.style)
        }
        packet.numbers(min(width, Self.unlimited), padding)
        packet.flag(isOneLine)
        packet.count(unstyled)
        packet.some(rules) { write($1, rooms ?? ([:], [:]), to: &$0) }
        packet.count(typed)
        packet.count(plain)
        packet.number(typing.caret)
        packet.some(given?.heights) { $0.point($1) }
        packet.some(given) { packet, given in
            packet.rect(given.used)
            packet.rect(given.extra)
            packet.list(given.lines) { packet, line in
                packet.range(line.range)
                packet.rect(line.rect)
                packet.rect(line.used)
                packet.number(line.baseline)
                packet.list(line.cells) { packet, cell in
                    packet.range(cell.range)
                    packet.numbers(cell.minX, cell.maxX)
                    packet.flag(cell.isRightToLeft)
                }
                packet.list(line.carets) { packet, caret in
                    packet.count(caret.index)
                    packet.number(caret.x)
                }
                packet.list(line.turned) { $0.range($1) }
            }
        }
        return packet
    }

    private func write(_ rules: LoomEditorLineRules, _ rooms: Rooms, to packet: inout TextEditorPacket) {
        let length = storage.length
        var opens: [Int] = [], closes: [Int] = [], location = 0
        while location < length {
            var next = 0
            characters.getParagraphStart(nil, end: &next, contentsEnd: nil, for: NSRange(location: location, length: 0))
            opens.append(location)
            closes.append(next - 1)
            location = next
        }
        var lines: [(at: Int, room: Room)] = []
        for (at, room) in rooms.low.sorted(by: { $0.key < $1.key }) where lines.last?.room != room { lines.append((at, room)) }
        packet.list(lines) { packet, line in
            packet.count(line.at)
            packet.numbers(line.room.x, line.room.width)
        }
        packet.list(rooms.tall.sorted { $0.key.at < $1.key.at }) { packet, line in
            packet.count(line.key.at)
            packet.numbers(line.key.height, line.value.x, line.value.width)
        }
        packet.list(opens + [length]) { packet, at in
            packet.count(at)
            packet.number(rules.before(at))
        }
        packet.list(closes) { packet, at in
            packet.count(at)
            packet.number(rules.after(at))
        }
    }

    private static func number(_ value: Any?) -> CGFloat {
        switch value {
        case let value as CGFloat: return value
        case let value as Double: return CGFloat(value)
        case let value as Int: return CGFloat(value)
        case let value as NSNumber: return CGFloat(value.doubleValue)
        default: return 0
        }
    }

    var used: CGRect {
        settle()
        return laid.used
    }

    var lastEmptyLine: CGRect {
        settle()
        return laid.ending
    }

    var typedHeight: CGFloat {
        settle()
        return laid.height
    }

    var containerSize: CGSize { CGSize(width: width > 0 ? min(used.width, width) : used.width, height: used.height) }

    func places(_ range: NSRange, upstream: Bool = false) -> TextEditorPlaces {
        settle()
        let key = Place(range: range, upstream: upstream)
        if let known = places[key] { return known }
        var packet = TextEditorPacket(), found = TextEditorPlaces()
        packet.range(range)
        packet.flag(upstream)
        if var reader = ask({ loom_editor_frames($0, packet.bytes, packet.bytes.count) }) {
            found.caret = reader.rect() ?? .zero
            found.isSoftStart = reader.flag() ?? false
            found.stem = reader.rect() ?? .zero
            let all = range == whole
            found.segments = reader.items(minimum: all ? 112 : 108) { TextEditorSegment(&$0, whole: all) } ?? []
            found.bands = reader.items(minimum: 32) { $0.rect() } ?? []
        }
        if places.count >= 32 { places = [:] }
        places[key] = found
        return found
    }

    func caret(at index: Int, upstream: Bool = false) -> CGRect { places(NSRange(location: index, length: 0), upstream: upstream).caret }

    var rows: [TextEditorSegment] { places(whole).segments }

    func row(at character: Int) -> TextEditorSegment? {
        character < storage.length ? places(NSRange(location: character, length: 1)).segments.first : nil
    }

    func hit(_ point: CGPoint) -> TextEditorHit {
        settle()
        var packet = TextEditorPacket(), hit = TextEditorHit()
        packet.point(point)
        if var reader = ask({ loom_editor_hit($0, packet.bytes, packet.bytes.count) }) {
            hit.index = reader.count() ?? 0
            hit.character = reader.count() ?? 0
            hit.letter = reader.count() ?? 0
            hit.nearest = reader.count() ?? 0
            hit.isUpstream = reader.flag() ?? false
        }
        return hit
    }

    func words(around index: Int) -> TextEditorWords {
        let length = storage.length
        func paragraph(_ index: Int) -> NSRange { characters.paragraphRange(for: NSRange(location: index, length: 0)) }
        func isBlank(_ range: NSRange) -> Bool { characters.rangeOfCharacter(from: .alphanumerics, options: [], range: range).location == NSNotFound }
        var range = paragraph(min(index, length)), before = range, after = range
        while before.location > 0 {
            before = paragraph(before.location - 1)
            range = NSUnionRange(before, range)
            if !isBlank(before) { break }
        }
        while NSMaxRange(after) < length {
            after = paragraph(NSMaxRange(after))
            range = NSUnionRange(range, after)
            if !isBlank(after) { break }
        }
        return .cuts(LoomTextEdit.dictionaryCuts(characters.substring(with: range)).map { range.location + $0 })
    }

    private func asking(_ name: String, from pose: TextEditorPose) -> TextEditorPacket {
        settle()
        var packet = TextEditorPacket()
        packet.text(name)
        packet.count(pose.anchor)
        packet.count(pose.head)
        packet.flag(pose.isUpstream)
        packet.flag(system == .windows)
        packet.flag(system == .mac)
        return packet
    }

    private func words(_ name: String, from pose: TextEditorPose) -> TextEditorWords { name.contains("Word") ? words(around: pose.head) : .cuts([]) }

    func moved(_ name: String, from pose: TextEditorPose, height: CGFloat) -> TextEditorPose? {
        var packet = asking(name, from: pose)
        packet.some(pose.goal) { $0.point($1) }
        packet.number(height)
        packet.words(words(name, from: pose))
        guard var reader = ask({ loom_editor_move($0, packet.bytes, packet.bytes.count) }) else { return nil }
        return reader.some { reader -> TextEditorPose? in
            guard let anchor = reader.count(), let head = reader.count(), let isUpstream = reader.flag(), let goal = reader.some({ $0.point() }) else { return nil }
            return TextEditorPose(anchor: anchor, head: head, isUpstream: isUpstream, goal: goal)
        } ?? nil
    }

    func erased(_ name: String, from pose: TextEditorPose) -> NSRange? {
        var packet = asking(name, from: pose)
        packet.words(words(name, from: pose))
        guard var reader = ask({ loom_editor_delete($0, packet.bytes, packet.bytes.count) }) else { return nil }
        return reader.some { $0.range() } ?? nil
    }

    func isRightToLeft(at index: Int) -> Bool { LoomWritingDirection.paragraphIsRightToLeft(storage, characters: characters, at: index) ?? false }

    func alignParagraphs(around range: NSRange, interfaceRightToLeft: Bool) {
        let length = storage.length, first = min(range.location, length)
        var location = characters.paragraphRange(for: NSRange(location: first, length: 0)).location
        let end = max(first, min(NSMaxRange(range), length) - 1)
        while location <= end, location < length {
            let paragraph = characters.paragraphRange(for: NSRange(location: location, length: 0))
            guard paragraph.length > 0 else { return }
            location = NSMaxRange(paragraph)
            let changes = LoomWritingDirection.paragraphAlignmentChanges(in: storage, paragraph: paragraph, rightToLeft: isRightToLeft(at: paragraph.location) || interfaceRightToLeft)
            guard let first = changes.first, let last = changes.last else { continue }
            changesItself = true
            for change in changes { storage.addAttribute(.paragraphStyle, value: change.value, range: change.range) }
            changesItself = false
            let changed = NSUnionRange(first.range, last.range)
            noteEdit(changed, length: changed.length)
            onEdit?(changed, 0, false, true)
        }
    }

    func aligned(_ attributes: [NSAttributedString.Key: Any], toRight: Bool) -> [NSAttributedString.Key: Any] {
        var result = attributes
        result[.paragraphStyle] = TextEditorParagraphStyle.aligned(attributes[.paragraphStyle], toRight: toRight)
        return result
    }

    func word(at index: Int) -> NSRange {
        let paragraph = characters.paragraphRange(for: NSRange(location: min(index, storage.length), length: 0))
        guard paragraph.length > 0 else { return NSRange(location: 0, length: 0) }
        let word = LoomTextEdit(characters.substring(with: paragraph), multiline: true).dictionaryWord(at: index - paragraph.location)
        return NSRange(location: paragraph.location + word.lowerBound, length: word.count)
    }

    func attachments(in range: NSRange) -> [TextEditorAttachment] {
        var found: [TextEditorAttachment] = []
        storage.enumerateAttributes(in: range, options: []) { fields, range, _ in
            guard let item = fields[.attachment] as? TextEditorInlineItem else { return }
            found.append(TextEditorAttachment(value: item, text: item.text, box: item.box(in: fields), range: range))
        }
        return found
    }

    func attachmentFrames(inset: CGFloat = 0, top: CGFloat = 0) -> [LoomTextAttachmentFrame] {
        settle()
        return laid.items.compactMap { item in
            let fields = storage.attributes(at: item.at, effectiveRange: nil)
            guard let attachment = fields[.attachment] as? LoomTextInlineAttachment else { return nil }
            let frame = attachment.box(in: fields).frame(line: item.line, glyph: item.glyph, inset: inset, top: top)
            return LoomTextAttachmentFrame(attachment: attachment, range: NSRange(location: item.at, length: 1), frame: frame)
        }
    }

    func setInk(_ color: LoomColor?, in range: NSRange) {
        if let color { inks.set(color, in: range) } else { inks.clear(range) }
    }

    func underline(_ range: NSRange, _ underline: TextEditorUnderline) { underlines.set(underline, in: range) }
    func clearUnderlines() { underlines = TextEditorMarks() }
    func flag(_ range: NSRange, _ mark: LoomTextCheckingSession.Mark) { spelling.set(mark, in: range) }
    func clearFlags(in range: NSRange) { spelling.clear(range) }
    func flagState(at index: Int) -> (state: Int, range: NSRange)? { spelling.run(at: index).map { ($0.value.rawValue, $0.range) } }
    func flags() -> [(mark: LoomTextCheckingSession.Mark, range: NSRange)] { spelling.runs.map { ($0.value, $0.range) } }
}

private extension NSAttributedString {
    var storable: NSAttributedString {
        #if canImport(Darwin)
        return self
        #else
        var runs: [(range: NSRange, fields: [NSAttributedString.Key: Any])] = [], isStorable = true, end = 0
        while end < length {
            var range = NSRange()
            let fields = attributes(at: end, effectiveRange: &range).mapValues { value -> Any in
                guard type(of: value) == CGFloat.self, let number = value as? CGFloat else { return value }
                isStorable = false
                return Double(number)
            }
            runs.append((range, fields))
            end = NSMaxRange(range)
        }
        guard !isStorable else { return self }
        let result = NSMutableAttributedString(string: string)
        for run in runs { result.setAttributes(run.fields, range: run.range) }
        return result
        #endif
    }
}

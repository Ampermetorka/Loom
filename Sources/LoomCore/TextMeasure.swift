import CLoomBridge
import LoomBridge
import Foundation
import LoomGeometry

public protocol LoomTextFontProvider: AnyObject {
    func loomTextFont(style: String, weight: String?, size: CGFloat?) -> LoomFont?
    var loomTextStyles: [String] { get }
}

public extension LoomTextFontProvider {
    package var fontsOfStyles: Value {
        func row(_ style: String, _ font: LoomFont, size: CGFloat? = nil) -> [Value] {
            #if canImport(AppKit)
            let family = font.familyName.flatMap { $0 == LoomFont.systemFont(ofSize: font.pointSize).familyName ? nil : $0 } ?? ""
            #else
            let family = font.face.name == LoomFontFace.systemName ? font.face.design : font.face.name
            #endif
            return [
                .string(style), .double(Double(size ?? font.pointSize)), .double(font.weight.number),
                .string(font.isMonospaced ? "monospaced" : family), .bool(false), .string(""),
            ]
        }
        let styles = Set(loomTextStyles)
        var plain: [Value] = [], own: [Value] = [], variants: [Value] = []
        let bases = styles.compactMap { name in name.lastIndex(of: ".").map { String(name[..<$0]) } }
        for style in styles.union(bases).union(["body"]).sorted() {
            if styles.contains(style), let dot = style.lastIndex(of: "."),
               let font = loomTextFont(style: String(style[..<dot]), weight: String(style[style.index(after: dot)...]), size: nil) {
                variants += row(style, font)
            }
            guard let base = loomTextFont(style: style, weight: nil, size: nil) else { continue }
            let isFree: (String) -> Bool = { !styles.contains("\(style).\($0)") }
            let contrast = base.weight.number < 600 ? LoomFontWeight.names.last(where: isFree) : LoomFontWeight.names.first(where: isFree)
            let isOwn = contrast.map { loomTextFont(style: style, weight: $0, size: nil)?.weight.number == base.weight.number } ?? true
            if isOwn { own += row(style, base) }
            let other = isOwn ? loomTextFont(style: style, weight: nil, size: base.pointSize + 1) : nil
            plain += row(style, other ?? base, size: base.pointSize)
        }
        return .list([.list(plain), .list(own), .list(variants)])
    }
}

public protocol LoomSpanTextLayout: AnyObject {
    func loomSpanTextSize(_ spans: Value, style: Style, maxWidth: CGFloat, lineLimit: Int?) -> (size: CGSize, lines: Int)?
    func loomDrawnWidth(_ spans: Value, style: Style) -> CGFloat?
}

public extension LoomSpanTextLayout {
    func loomDrawnWidth(_ spans: Value, style: Style) -> CGFloat? { nil }
}

public enum LoomTextMeasure {
    public static func centeredPen(for ink: CGRect, in rect: CGRect, scale: CGFloat) -> CGPoint {
        CGPoint(x: floorToScreenPixels(scale, rect.midX - ink.midX), y: floorToScreenPixels(scale, rect.midY - ink.midY))
    }

    private static let limits = loom_text_limits()
    public static let glyphCountLimit = limits.clusters
    public static let linesLimit = limits.lines
    public static let inkLimit = limits.ink
    public static let spanLimit = limits.spans

    public struct Cluster: Equatable {
        public let text: String
        public let location: Int
        public let length: Int
        public let line: Int
        public let x: CGFloat
        public let caret: CGFloat
        public var caretEnd: CGFloat = 0
        public let advance: CGFloat
        public let top: CGFloat
        public let baseline: CGFloat
        public let token: Bool
        public let fontName: String
        public let fontSize: CGFloat
        public let glyphs: Int
        public let glyphIndex: Int
        public var lineAscent: CGFloat = 0
        public var lineDescent: CGFloat = 0

        public init(text: String, location: Int, length: Int, line: Int, x: CGFloat, caret: CGFloat, caretEnd: CGFloat = 0,
                    advance: CGFloat, top: CGFloat, baseline: CGFloat, token: Bool, fontName: String, fontSize: CGFloat,
                    glyphs: Int, glyphIndex: Int, lineAscent: CGFloat = 0, lineDescent: CGFloat = 0) {
            (self.text, self.location, self.length, self.line, self.x, self.caret, self.caretEnd) = (text, location, length, line, x, caret, caretEnd)
            (self.advance, self.top, self.baseline, self.token, self.fontName, self.fontSize) = (advance, top, baseline, token, fontName, fontSize)
            (self.glyphs, self.glyphIndex, self.lineAscent, self.lineDescent) = (glyphs, glyphIndex, lineAscent, lineDescent)
        }
    }

    private static let clusterShape = LoomShape.builder([
        "baseline", "caret", "caretEnd", "font", "glyphIndex", "glyphs", "index", "length", "line",
        "lineAscent", "lineDescent", "size", "text", "top", "truncation", "width", "x",
    ])
    private static let lineShape = LoomShape.builder(["baseline", "index", "ink", "length", "text", "width"])
    private static let frameShape = LoomShape.builder(["height", "rtl", "width", "y"])
    private static let fontShape = LoomShape.builder(["ascender", "capHeight", "descender", "leading", "xHeight"])

    public static func clusterValue(_ c: Cluster) -> Value {
        clusterShape.make(
            .double(Double(c.baseline)), .double(Double(c.caret)), .double(Double(c.caretEnd)), .string(c.fontName),
            .int(c.glyphIndex), .int(c.glyphs), .int(c.location), .int(c.length), .int(c.line),
            .double(Double(c.lineAscent)), .double(Double(c.lineDescent)), .double(Double(c.fontSize)),
            .string(c.text), .double(Double(c.top)), .bool(c.token), .double(Double(c.advance)), .double(Double(c.x))
        )
    }

    public static func lineValue(text: String, index: Int, length: Int, width: Double, baseline: Double, ink: LoomRect?) -> Value {
        lineShape.make(.double(baseline), .int(index), rectValue(ink), .int(length), .string(text), .double(width))
    }

    public static func frameValue(y: Double, width: Double, height: Double, line: Int, lineLimit: Int?, startsRightToLeft: Bool, containsRightToLeft: Bool) -> Value {
        let rtl = LoomTextDirection.isRightToLeftLine(line, lineLimit: lineLimit, starts: startsRightToLeft, contains: containsRightToLeft)
        return frameShape.make(.double(height), .bool(rtl), .double(width.rounded(.up)), .double(y))
    }

    public static func fontMetricsValue(ascender: Double, descender: Double, leading: Double, capHeight: Double, xHeight: Double) -> Value {
        fontShape.make(.double(ascender), .double(capHeight), .double(descender), .double(leading), .double(xHeight))
    }

    public static func rectValue(_ rect: LoomRect?) -> Value {
        guard let rect, !rect.isNull, rect.minX.isFinite, rect.minY.isFinite, rect.width.isFinite, rect.height.isFinite,
              rect.width > 0, rect.height > 0 else { return .null }
        return .list([.double(Double(rect.minX)), .double(Double(rect.minY)), .double(Double(rect.width)), .double(Double(rect.height))])
    }

    public static func inkScale(_ value: Value) -> Double? {
        let scale = loom_text_ink_scale(value.asDouble ?? 0)
        return scale == 0 ? nil : scale
    }

    public static func sizeValue(_ width: Double, _ height: Double, lines: Int? = nil) -> Value { lines.map { .list([.double(width), .double(height), .int($0)]) } ?? .list([.double(width), .double(height)]) }

    static let environmentQueryNames = ["text.drawingSize", "text.measure", "text.frames", "text.containerSize", "text.size", "text.clusters"]
    static let standardQueryNames = environmentQueryNames + ["text.lines", "text.font", "text.ink"]

    public static func width(_ value: Value?) -> CGFloat { loom_text_width(value?.asDouble ?? 0) }
    public static func lineLimit(_ value: Value?) -> Int? {
        let limit = loom_text_limit(Int64(value?.asInt ?? 0))
        return limit == 0 ? nil : Int(limit)
    }

    static let measuredFontFields: [(String, PropKey)] = [("style", .font), ("size", .fontSize), ("weight", .fontWeight), ("design", .fontDesign), ("features", .fontFeatures), ("kern", .kerning), ("truncation", .truncation), ("markdown", .markdown)]

    public static func rendererStyle(_ font: Value) -> Style? {
        var style = Style()
        switch font {
        case let .record(r):
            guard r["name"] == nil else { return nil }
            for (field, key) in measuredFontFields {
                if let value = r[field] { style.apply(key, value) }
            }
            if r["monospaced"]?.isTruthy == true {
                style.apply(.monospaced, .bool(true))
            } else if r["digits"]?.isTruthy == true {
                style.apply(.monospaced, .string("digits"))
            }
        case .int, .double:
            style.apply(.font, font)
        default:
            return nil
        }
        return style
    }

    static func spanRecord(_ item: Value) -> LoomRecord {
        guard case let .record(record) = item else { return LoomRecord() }
        return record
    }

    public static func spanFontValue(_ span: LoomRecord, base: Value) -> Value {
        let inner = span["font"] ?? .null, nested = spanRecord(inner)
        var result = spanRecord(base)
        let scalar: Bool
        if case .record = base { scalar = false } else { scalar = !base.isNull }
        let data = LoomRustPacket.compactRecord(.record(span))
        var slots = [UInt32](repeating: 0, count: span.count + nested.count + 2)
        let count = loom_text_span_font(data, data.count, scalar, &slots, slots.count)
        for slot in slots.prefix(count) {
            let i = Int(slot & 0xffffff)
            switch slot >> 24 {
            case 1: result[span.keys[i]] = span.values[i]
            case 2: result[nested.keys[i]] = nested.values[i]
            case 3: result["monospaced"] = span.values[i]
            case 4: result["design"] = .string("rounded")
            case 5: result["size"] = base
            default: result["size"] = inner
            }
        }
        return .record(result)
    }

    private static let plans = ["text.measure", "text.size", "text.drawingSize"].map { (name: String) in loom_text_measurement(name, name.utf8.count) }

    public static func hostMeasurement(_ name: String, _ args: [Value], layout: LoomSpanTextLayout) -> Value? {
        guard var spans = args.first else { return nil }
        let empty: Bool
        switch spans {
        case let .list(items): empty = !items.prefix(LoomSpans.maxSpans).contains { !LoomSpans.text($0).isEmpty }
        case let .spans(parsed): empty = parsed.string.isEmpty
        case let .string(text): empty = text.isEmpty
        default: return nil
        }
        let font = args.count > 1 && !args[1].isNull ? args[1] : .int(13)
        guard let style = rendererStyle(font) else { return nil }
        let plan = Self.plans[name == "text.measure" ? 0 : name == "text.drawingSize" ? 2 : 1]
        if empty { return sizeValue(0, 0, lines: plan.drawing ? nil : 0) }
        if case let .string(text) = spans { spans = .spans(LoomParsedSpans(plain: text)) }
        let maxWidth = width(args.count > 2 ? args[2] : nil), lines = lineLimit(args.count > 3 ? args[3] : nil)
        guard let result = layout.loomSpanTextSize(spans, style: style, maxWidth: maxWidth, lineLimit: lines) else { return nil }
        let width = loom_text_answer_width(plan, result.size.width, result.size.height, Int64(result.lines))
        guard width >= 0 else { return nil }
        if plan.drawing { return sizeValue(layout.loomDrawnWidth(spans, style: style) ?? width, result.size.height) }
        return sizeValue(width, result.size.height, lines: result.lines)
    }

    static func outlineTransform(at position: LoomPoint, advance: CGFloat) -> LoomTransform {
        LoomTransform(a: 1, b: 0, c: 0, d: -1, tx: position.x - advance / 2, ty: -position.y)
    }

    public static func outlineRect(_ bounds: LoomRect, scale: CGFloat) -> LoomRect {
        let ink = loom_text_outline(bounds.minX, bounds.minY, bounds.width, bounds.height, scale)
        return LoomRect(x: ink.x, y: ink.y, width: ink.width, height: ink.height)
    }

    public struct FontKey: Hashable {
        public var size: CGFloat
        public var weight: String
        public var design: String
        public var monospaced: Bool
        public var digits: Bool
        public var features: String = ""
        public var name: String = ""
        public var kern: CGFloat = 0
        public var style: String = ""
        public var explicitWeight: Bool = false
        public var explicitSize: Bool = false
        public var truncation: String = ""
        public var markdown: String = ""
    }

    struct StyleKey: Hashable {
        let name: String
        let size: CGFloat
    }

    public struct Shaped {
        public let lines: [LoomShapedLine]
        public let width: CGFloat
        public let lineHeight: CGFloat
        public let spacing: CGFloat
        public let font: LoomFont

        public var height: CGFloat { CGFloat(lines.count) * (lineHeight + spacing) }
    }

    public typealias HostFont = (_ size: CGFloat, _ weight: LoomFontWeight) -> LoomFont
    static let lock = NSLock()
    static var fonts: [FontKey: LoomFont] = [:]
    private static var specFonts: [FontSpec: LoomFont] = [:]
    package struct MeasureCache<Key: Hashable, Measurement> {
        private var values: [Key: Measurement] = [:]
        private var ring: [Key] = []
        private var next = 0
        let limit: Int

        package init(limit: Int) {
            precondition(limit > 0)
            self.limit = limit
        }

        package subscript(key: Key) -> Measurement? { values[key] }

        package mutating func insert(_ value: Measurement, for key: Key) {
            guard values.updateValue(value, forKey: key) == nil else { return }
            if ring.count < limit {
                ring.append(key)
            } else {
                values.removeValue(forKey: ring[next])
                ring[next] = key
                next = (next + 1) % limit
            }
        }
    }

    static var hostFont: HostFont?
    static var hostDigitFont: HostFont?
    static var revision = 0
    #if canImport(AppKit) && canImport(CoreText)
    static var details = TextDetails()
    #endif

    package static var fontsRevision: Int { lock.withLock { revision } }
    package static func hostFont(size: CGFloat, weight: LoomFontWeight) -> LoomFont? { lock.withLock { hostFont }?(size, weight) }

    public static func setHostFont(_ provider: HostFont?, digits: HostFont? = nil) {
        resetFonts {
            hostFont = provider
            hostDigitFont = digits
        }
    }

    static func resetFonts(_ update: () -> Void = {}) {
        lock.lock()
        defer { lock.unlock() }
        update()
        revision += 1
        fonts.removeAll()
        specFonts.removeAll(keepingCapacity: true)
        #if canImport(AppKit) && canImport(CoreText)
        details = TextDetails()
        #endif
    }

    private static let fieldLock = NSLock()
    private typealias FontFields = (size: Int, weight: Int, design: Int, mono: Int, digits: Int, features: Int,
                                    name: Int, kern: Int, style: Int, truncation: Int, markdown: Int)
    private static var fontFields: (LoomShape, FontFields)?

    public static func fontKey(_ value: Value) -> FontKey {
        guard case let .record(r) = value else {
            return FontKey(size: loom_text_font_size(value.asDouble ?? .nan), weight: "regular", design: "", monospaced: false, digits: false)
        }
        let slots = fieldLock.withLock {
            if let (shape, slots) = fontFields, shape === r.shape { return slots }
            func slot(_ name: String) -> Int { r.shape.index(of: name) ?? -1 }
            let slots: FontFields = (slot("size"), slot("weight"), slot("design"), slot("monospaced"), slot("digits"), slot("features"),
                                     slot("name"), slot("kern"), slot("style"), slot("truncation"), slot("markdown"))
            fontFields = (r.shape, slots)
            return slots
        }
        func field(_ index: Int) -> Value? { index < 0 ? nil : r.values[index] }
        let weight = field(slots.weight)?.asString, design = field(slots.design)?.asString ?? "", name = field(slots.name)?.asString ?? ""
        let style = field(slots.style)?.asString ?? "", truncation = field(slots.truncation)?.asString ?? "", markdown = field(slots.markdown)?.asString ?? ""
        let info = loom_text_font(field(slots.size)?.asDouble ?? .nan, field(slots.kern)?.asDouble ?? 0, name.utf8.count, style.utf8.count, markdown.utf8.count,
                                  design, design.utf8.count, truncation, truncation.utf8.count)
        var features = ""
        if let tags = field(slots.features)?.asList {
            let data = LoomRustPacket(.list(tags), compact: true).bytes
            features = String(decoding: (try? loom_text_feature_tags(0, data, data.count).bytes()) ?? [], as: UTF8.self)
        }
        return FontKey(size: info.size, weight: weight ?? "regular", design: info.design ? design : "", monospaced: field(slots.mono)?.isTruthy ?? false,
                       digits: field(slots.digits)?.isTruthy ?? false, features: features, name: info.name ? name : "", kern: info.kern,
                       style: info.style ? style : "", explicitWeight: weight != nil, explicitSize: info.sized,
                       truncation: info.truncation ? truncation : "", markdown: info.markdown ? markdown : "")
    }

    public static func fontWeight(_ name: String) -> LoomFontWeight { LoomFontWeight(named: name) }
    public static func font(_ value: Value) -> LoomFont { font(fontKey(value)) }

    public static func font(_ key: FontKey, fonts: LoomTextFontProvider?) -> LoomFont {
        guard !key.style.isEmpty, let fonts,
              let styled = fonts.loomTextFont(style: key.style, weight: key.explicitWeight ? key.weight : nil, size: key.explicitSize ? key.size : nil) else { return font(key) }
        return styled
    }

    static func styleKey(_ key: FontKey, fonts: LoomTextFontProvider?) -> StyleKey? {
        guard !key.style.isEmpty, fonts != nil else { return nil }
        let resolved = font(key, fonts: fonts)
        return StyleKey(name: resolved.fontName, size: resolved.pointSize)
    }

    private static func namesStyle(_ font: Value) -> Bool { spanRecord(font)["style"] != nil }

    static func styleKey(_ font: Value, fonts: LoomTextFontProvider?) -> StyleKey? {
        guard fonts != nil, namesStyle(font) else { return nil }
        return styleKey(fontKey(font), fonts: fonts)
    }

    static func truncationType(_ name: String) -> LoomLineTruncation {
        switch name {
        case "middle": return .middle
        case "start": return .start
        default: return .end
        }
    }

    package static func font(_ spec: FontSpec, size: CGFloat, fallback: () -> LoomFont) -> LoomFont {
        let (known, provider, version) = lock.withLock { (specFonts[spec], spec.digits == true ? hostDigitFont : hostFont, revision) }
        if let known { return known }
        let plain = spec.monospaced != true && (spec.designName == nil || spec.designName == "app") && spec.featureSet == 0
        let made = plain ? provider?(size, fontWeight(spec.weight ?? "regular")) : nil
        return kept(made ?? fallback(), since: version) {
            if specFonts.count >= 64 { specFonts.removeAll(keepingCapacity: true) }
            specFonts[spec] = $0
        }
    }

    public static func font(_ key: FontKey) -> LoomFont {
        let (known, provider, resolvedRevision) = lock.withLock { (fonts[key], key.digits ? hostDigitFont : hostFont, revision) }
        if let known { return known }
        let weight = fontWeight(key.weight)
        var made: LoomFont
        if key.digits {
            made = provider?(key.size, weight) ?? LoomFont.monospacedDigitSystemFont(ofSize: key.size, weight: weight)
        } else if key.monospaced {
            made = LoomFont.monospacedSystemFont(ofSize: key.size, weight: weight)
        } else if !key.name.isEmpty, let named = LoomFont.named(key.name, size: key.size) {
            made = named
        } else {
            made = provider?(key.size, weight) ?? LoomFont.systemFont(ofSize: key.size, weight: weight)
        }
        if !key.design.isEmpty { made = made.designed(key.design, size: key.size) }
        if !key.features.isEmpty { made = made.featured(key.features, size: key.size) }
        return kept(made, since: resolvedRevision) {
            if fonts.count > 64 { fonts.removeAll() }
            fonts[key] = $0
        }
    }

    static func kept<Answer>(_ answer: Answer, since version: Int, _ keep: (Answer) -> Void) -> Answer {
        lock.lock()
        if revision == version { keep(answer) }
        lock.unlock()
        return answer
    }

    #if canImport(AppKit) && canImport(CoreText)
    public static func outline(_ text: String, font: LoomFont, scale: CGFloat) -> (path: CGPath, rect: CGRect)? {
        guard scale > 0 else { return nil }
        let string = LoomTypesetter.Text(text, font: font)
        let advance = string.size.width
        let line = string.line
        let path = CGMutablePath()
        line.outlines { glyph, position in
            path.addPath(glyph, transform: outlineTransform(at: LoomPoint(position), advance: advance).cgAffineTransform)
        }
        guard !path.isEmpty else { return nil }
        return (path, outlineRect(LoomRect(path.boundingBoxOfPath), scale: scale).cgRect)
    }

    static func words(_ source: Value, font: Value, fonts: LoomTextFontProvider? = nil) -> LoomTypesetter.Text? {
        if case let .list(spans) = source { return attributed(spans, font: font, fonts: fonts) }
        let key = fontKey(font)
        return LoomTypesetter.Text(source.text, font: self.font(key, fonts: fonts), kern: key.kern)
    }

    static func containerValue(_ text: String, font: Value, maxWidth: Value?, fonts: LoomTextFontProvider? = nil) -> Value {
        guard text.utf16.count <= linesLimit, let size = words(.string(text), font: font, fonts: fonts)?.containerSize(width: width(maxWidth)) else { return .null }
        return sizeValue(Double(size.width), Double(size.height))
    }

    static func frameValues(_ source: Value, font: Value, maxWidth: Value?, lineLimit: Value?, fonts: LoomTextFontProvider? = nil) -> Value {
        let limit = self.lineLimit(lineLimit)
        guard let words = words(source, font: font, fonts: fonts), words.length <= linesLimit else { return .null }
        guard let shaped = shape(words, maxWidth: width(maxWidth), lineLimit: limit, truncation: truncationType(fontKey(font).truncation)) else { return .list([]) }
        let height = shaped.lineHeight, spacing = shaped.spacing
        let baseline = height - spacing * 2 + LoomTextBaseline.lift(shaped.font, lineHeight: height, spacing: spacing)
        return .list(shaped.lines.enumerated().map { index, line in
            frameValue(y: Double(CGFloat(index) * (height + spacing) + baseline), width: Double(LoomTypesetter.lineWidth(line)), height: Double(height), line: index,
                       lineLimit: limit, startsRightToLeft: line.startsRightToLeft, containsRightToLeft: line.containsRightToLeft)
        })
    }

    static func lineValues(_ source: Value, font: Value, maxWidth: Value?) -> Value {
        guard let string = words(source, font: font) else { return .null }
        guard string.length > 0 else { return .list([]) }
        guard string.length <= linesLimit, let base = string.font else { return .null }
        let baseline = Double(LoomTextBaseline.first(base))
        let breaker = LoomTypesetter.Breaker(string.bridged), characters = string.string as NSString, width = width(maxWidth)
        var lines: [Value] = []
        var start = 0
        while start < string.length {
            let count = breaker.count(at: start, width: width)
            let line = breaker.line(at: start, count: count)
            let ink = line.imageBounds
            let rect = ink.isNull ? nil : LoomRect(x: ink.minX, y: -ink.maxY, width: ink.width, height: ink.height)
            lines.append(lineValue(text: characters.substring(with: NSRange(location: start, length: count)), index: start, length: count,
                                   width: Double(LoomTypesetter.lineWidth(line)), baseline: baseline, ink: rect))
            start += count
        }
        return .list(lines)
    }

    static func ink(_ text: String, font value: Value, scale: Value) -> Value {
        guard !text.isEmpty, text.utf16.count <= inkLimit else { return .null }
        let key = fontKey(value)
        let rect: LoomRect
        if scale != .null {
            guard let scale = inkScale(scale), let outline = outline(text, font: font(key), scale: CGFloat(scale)) else { return .null }
            rect = LoomRect(outline.rect)
        } else {
            let bounds = LoomTypesetter.line(text, font: font(key), kern: key.kern).glyphPathBounds
            guard !bounds.isNull else { return .null }
            rect = LoomRect(x: bounds.minX, y: -bounds.maxY, width: bounds.width, height: bounds.height)
        }
        return rectValue(rect)
    }

    static func fontMetrics(_ value: Value) -> Value {
        let font = self.font(value)
        return fontMetricsValue(ascender: Double(font.ascender), descender: Double(font.descender), leading: Double(font.leading),
                                capHeight: Double(font.capHeight), xHeight: Double(font.xHeight))
    }

    public static func glyphCount(_ text: String) -> Int? {
        guard text.utf16.count <= glyphCountLimit else { return nil }
        return LoomTypesetter.line(text).glyphCount
    }

    public static func rightToLeft(_ text: String) -> Bool {
        guard !text.isEmpty, text.utf16.count <= glyphCountLimit else { return false }
        return LoomTypesetter.line(text).startsRightToLeft
    }

    static func markdownSpans(_ text: String, key: FontKey) -> [Value] {
        let options = LoomRichMarkdown.search | (key.markdown == LoomRichMarkdown.linksOnly ? 0 : UInt64(LOOM_MARKDOWN_BOLD))
        var input = LoomRustReader((try? loom_text_weights(options, text, text.utf8.count).bytes()) ?? [])
        return input.items(minimum: 5) { row -> Value? in
            guard let bold = row.byte(), let part = row.utf8() else { return nil }
            return bold == 0 ? .record(["text": .string(part)]) : .record(["text": .string(part), "weight": .string(key.markdown)])
        } ?? []
    }

    public static func shape(_ text: String, font: LoomFont, kern: CGFloat = 0, maxWidth: CGFloat, lineLimit: Int?, exact: Bool = false, truncation: LoomLineTruncation = .end, endsAtHardBreak: Bool = true) -> Shaped? {
        shape(LoomTypesetter.Text(text, font: font, kern: kern), maxWidth: maxWidth, lineLimit: lineLimit, exact: exact, truncation: truncation, endsAtHardBreak: endsAtHardBreak)
    }

    public static func shape(_ text: LoomTypesetter.Text, maxWidth: CGFloat, lineLimit: Int?, exact: Bool = false, truncation: LoomLineTruncation = .end, endsAtHardBreak: Bool = true) -> Shaped? {
        guard text.length > 0, maxWidth.isFinite, maxWidth > 0, let font = text.font else { return nil }
        guard let lines = LoomTypesetter.lines(text.bridged, maxWidth: maxWidth, lineLimit: lineLimit, truncation: truncation, exact: exact, endsAtHardBreak: endsAtHardBreak,
                                               mark: LoomTypesetter.Text.mark, kern: text.runs.first?.kern ?? 0) else { return nil }
        return Shaped(lines: lines.lines, width: lines.width, lineHeight: lines.lineHeight, spacing: lines.spacing, font: font)
    }

    static func spanFontKey(_ span: LoomRecord, base: Value) -> FontKey {
        fontKey(spanFontValue(span, base: base))
    }

    public static func attributed(_ spans: [Value], font base: Value, fonts: LoomTextFontProvider? = nil) -> LoomTypesetter.Text? {
        guard spans.count <= spanLimit else { return nil }
        var runs: [LoomTypesetter.Run] = []
        var length = 0
        for item in spans {
            let text = LoomSpans.text(item)
            guard !text.isEmpty else { continue }
            let key = spanFontKey(spanRecord(item), base: base)
            runs.append(LoomTypesetter.Run(text, font: font(key, fonts: fonts), kern: key.kern))
            length += text.utf16.count
            guard length <= 65_536 else { return nil }
        }
        return LoomTypesetter.Text(runs)
    }

    public static func drawingSize(_ text: String, font: Value, fonts: LoomTextFontProvider? = nil) -> Value {
        let size = words(.string(text), font: font, fonts: fonts)?.size ?? .zero
        return sizeValue(Double(size.width), Double(size.height))
    }

    public static func measure(_ source: Value, font: Value, maxWidth: Value?, lineLimit: Value?, exact: Bool = false, fonts: LoomTextFontProvider? = nil) -> [Double] {
        let key = fontKey(font), isMarked = source.asList == nil && !key.markdown.isEmpty
        guard let words = words(isMarked ? .list(markdownSpans(source.text, key: key)) : source, font: font, fonts: fonts),
              let shaped = shape(words, maxWidth: width(maxWidth), lineLimit: self.lineLimit(lineLimit), exact: exact, truncation: truncationType(key.truncation), endsAtHardBreak: false) else { return [0, 0, 0] }
        return [Double(shaped.width), Double(shaped.height), Double(shaped.lines.count)]
    }

    public static func clusters(_ text: String, font: LoomFont, kern: CGFloat = 0, maxWidth: CGFloat, lineLimit: Int?, truncation: LoomLineTruncation = .end) -> [Cluster] {
        clusters(LoomTypesetter.Text(text, font: font, kern: kern), maxWidth: maxWidth, lineLimit: lineLimit, truncation: truncation)
    }

    public static func clusters(_ text: LoomTypesetter.Text, maxWidth: CGFloat, lineLimit: Int?, truncation: LoomLineTruncation = .end) -> [Cluster] {
        guard let shaped = shape(text, maxWidth: maxWidth, lineLimit: lineLimit, truncation: truncation) else { return [] }
        let font = shaped.font
        let string = text.string as NSString
        var out: [Cluster] = []
        for (li, line) in shaped.lines.enumerated() {
            let top = CGFloat(li) * (shaped.lineHeight + shaped.spacing)
            let baseline = top + shaped.lineHeight - shaped.spacing * 2 + LoomTextBaseline.lift(font, lineHeight: shaped.lineHeight, spacing: shaped.spacing)
            let metrics = line.metrics, lineAscent = metrics.ascent, lineDescent = metrics.descent
            var lineGlyphs = 0
            for run in line.glyphRuns {
                let glyphs = run.glyphs, n = glyphs.count
                guard n > 0 else { continue }
                let firstGlyph = lineGlyphs
                lineGlyphs += n
                let token = LoomTypesetter.Text.isToken(run), runFont = run.font
                let fontName = runFont?.postScriptName ?? font.fontName, fontSize = (runFont ?? font).pointSize
                let groups = token ? [LoomGlyphGroup(location: -1, glyphs: 0..<n)] : Array(LoomGlyphGroups(glyphs.map(\.index), in: string))
                let ranges = LoomGlyphGroup.ranges(of: groups, runEnd: NSMaxRange(run.characterRange), in: string)
                for (group, range) in zip(groups, ranges) {
                    let extent = LoomLineExtent(of: glyphs[group.glyphs])
                    let x = extent.minX, advance = max(0, extent.maxX - extent.minX), glyphIndex = firstGlyph + group.glyphs.lowerBound
                    if group.location < 0 {
                        out.append(Cluster(text: "…", location: -1, length: 0, line: li, x: x, caret: x, caretEnd: x + advance, advance: advance,
                                           top: top, baseline: baseline, token: true, fontName: fontName, fontSize: fontSize, glyphs: group.glyphs.count,
                                           glyphIndex: glyphIndex, lineAscent: lineAscent, lineDescent: lineDescent))
                        continue
                    }
                    out.append(Cluster(text: string.substring(with: range), location: range.location, length: range.length, line: li, x: x,
                                       caret: line.caret(at: range.location).primary, caretEnd: line.caret(at: NSMaxRange(range)).primary,
                                       advance: advance, top: top, baseline: baseline, token: false, fontName: fontName, fontSize: fontSize,
                                       glyphs: group.glyphs.count, glyphIndex: glyphIndex, lineAscent: lineAscent, lineDescent: lineDescent))
                }
            }
        }
        return out
    }

    public static func clusterValues(_ source: Value, font: Value, maxWidth: Value?, lineLimit: Value?, fonts: LoomTextFontProvider? = nil) -> Value {
        guard let words = words(source, font: font, fonts: fonts) else { return .null }
        let list = clusters(words, maxWidth: width(maxWidth), lineLimit: self.lineLimit(lineLimit), truncation: truncationType(fontKey(font).truncation))
        guard list.count <= glyphCountLimit else { return .null }
        return .list(list.map(clusterValue))
    }

    static func spanStyleIdentity(_ spans: [Value], base: Value, fonts: LoomTextFontProvider?) -> StyleKey? {
        guard fonts != nil else { return nil }
        let isBaseStyled = namesStyle(base)
        var names: [String] = []
        for span in spans.prefix(spanLimit).lazy.map(spanRecord) where isBaseStyled || span["style"] != nil || span["font"].map(namesStyle) == true {
            let key = spanFontKey(span, base: base)
            guard let style = styleKey(key, fonts: fonts) else { continue }
            names.append("\(style.name)@\(style.size)")
        }
        return names.isEmpty ? nil : StyleKey(name: names.joined(separator: "|"), size: 0)
    }

    static func rendererMeasure(_ source: Value, font: Value, maxWidth: Value?, lineLimit: Value?, layout: LoomSpanTextLayout?) -> [Double]? {
        guard let layout, case let .record(record) = font, record["rendered"]?.isTruthy == true, case .list = source, !LoomSpans.plainText(source).isEmpty, let style = rendererStyle(font),
              let shaped = layout.loomSpanTextSize(source, style: style, maxWidth: width(maxWidth), lineLimit: self.lineLimit(lineLimit)) else { return nil }
        return [Double(shaped.size.width), Double(shaped.size.height), Double(shaped.lines)]
    }

    static func value(_ size: [Double]) -> Value {
        sizeValue(size[0], size[1], lines: Int(size[2]))
    }

    static func query(_ name: String, _ args: [Value], environment: AnyObject? = nil) -> Value {
        if name == "text.measure", let size = rendererMeasure(args.first ?? .null, font: args.count > 1 ? args[1] : .null, maxWidth: args.count > 2 ? args[2] : nil,
                                                              lineLimit: args.count > 3 ? args[3] : nil, layout: environment as? LoomSpanTextLayout) { return value(size) }
        let fonts = environmentQueryNames.contains(name) ? environment as? LoomTextFontProvider : nil
        guard let question = TextDetails.Question(name, args, fonts: fonts) else { return measured(name, args, fonts: fonts) }
        let (known, version) = lock.withLock { (details.answer(to: question), revision) }
        return known ?? kept(measured(name, args, fonts: fonts), since: version) { details.keep($0, for: question) }
    }

    private static func measured(_ name: String, _ args: [Value], fonts: LoomTextFontProvider?) -> Value {
        let first = args.first ?? .null, font = args.count > 1 ? args[1] : .null
        let maxWidth = args.count > 2 ? args[2] : nil, limit = args.count > 3 ? args[3] : nil
        switch name {
        case "text.drawingSize": return drawingSize(first.text, font: font, fonts: fonts)
        case "text.measure", "text.size": return value(measure(first, font: font, maxWidth: maxWidth, lineLimit: limit, exact: name == "text.size", fonts: fonts))
        case "text.frames": return frameValues(first, font: font, maxWidth: maxWidth, lineLimit: limit, fonts: fonts)
        case "text.containerSize": return containerValue(first.text, font: font, maxWidth: maxWidth, fonts: fonts)
        case "text.clusters": return clusterValues(first, font: font, maxWidth: maxWidth, lineLimit: limit, fonts: fonts)
        case "text.lines": return lineValues(first, font: font, maxWidth: maxWidth)
        case "text.font": return fontMetrics(first)
        case "text.ink": return ink(first.text, font: font, scale: maxWidth ?? .null)
        default: return .null
        }
    }
    #else
    static func query(_ name: String, _ args: [Value], environment: AnyObject? = nil) -> Value { .null }
    #endif
}

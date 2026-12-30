import CLoomBridge
import CLoomMacDisplay
import Foundation
import LoomCore

final class TextMorph {
    static let maxGlyphs = 600, maxBands = 160
    static let easeOut = CAMediaTimingFunction(name: .easeOut)

    let container: CALayer
    let target: UInt64
    let size: CGSize
    let total: Double
    let counts: Counts
    let drawn: Drawn?
    private(set) var ended = false

    #if DEBUG
    static var live = 0
    #endif

    struct Counts: Equatable {
        let moved: Int
        let removed: Int
        let inserted: Int
        let lines: Int
    }

    struct Side {
        let box: TextBox
        let color: CGColor
        let bounds: CGRect
        let inset: Insets
        let align: Align

        var at: CGPoint { TextLayer.origin(box, bounds: bounds, inset: inset, align: align) }
        var isHosted: Bool { box.key.host != nil }

        func matchesLines(of other: Side) -> Bool {
            !box.truncated && !other.box.truncated && CFEqual(color, other.color) && box.key.font == other.box.key.font
        }

        func atlas(scale: CGFloat, space: CGColorSpace, limit: Int, range: NSRange? = nil) -> LoomGlyphAtlas.BuildResult {
            LoomGlyphAtlas.makeResult(box: box, color: color, bounds: bounds, scale: scale, inset: inset, align: align, space: space, limit: limit, range: range)
        }

        func image(scale: CGFloat, space: CGColorSpace) -> CGImage? {
            TextRasterizer.draw(box, color: color, size: bounds.size, scale: scale, inset: inset, align: align, space: space)
        }

        func lines(ranged: Bool) -> [LoomTextMorphLine] {
            let at = at
            return zip(box.lines, box.origins).map { line, origin in
                let range = ranged ? line.characterRange : NSRange(), metrics = line.metrics
                return LoomTextMorphLine(start: range.location, end: NSMaxRange(range), x: at.x + origin.x, baseline: at.y + origin.y,
                                         ascent: metrics.ascent, descent: metrics.descent, mixed: !line.runsLeftToRight)
            }
        }
    }

    struct Drawn {
        let side: Side
        let ink: Int
        let atlas: LoomGlyphAtlas
        let scale: CGFloat
        let space: CGColorSpace

        func matches(_ other: Side, scale: CGFloat, space: CGColorSpace) -> Bool {
            side.box === other.box && ink == other.box.inkVersion && other.box.key.host == nil && side.bounds == other.bounds && side.inset == other.inset && side.align == other.align
                && self.scale == scale && self.space === space && CFEqual(side.color, other.color)
        }
    }

    private init(container: CALayer, target: UInt64, size: CGSize, total: Double, counts: Counts, drawn: Drawn? = nil) {
        self.container = container
        self.target = target
        self.size = size
        self.total = total
        self.counts = counts
        self.drawn = drawn
        #if DEBUG
        TextMorph.live += 1
        #endif
    }

    deinit {
        #if DEBUG
        TextMorph.live -= 1
        #endif
    }

    static func make(from old: Side, to new: Side, shift: CGPoint, scale: CGFloat, space: CGColorSpace, curve: LoomCurve?, drawn: Drawn? = nil) -> TextMorph? {
        let build = Build(old: old, new: new, shift: shift, scale: scale, space: space, curve: curve)
        return build.letters(drawn) ?? build.window() ?? build.bands()
    }

    private final class Build {
        let old: Side
        let new: Side
        let shift: CGPoint
        let scale: CGFloat
        let space: CGColorSpace
        let curve: LoomCurve?
        private let units: [UInt16]
        private lazy var keepsLines = old.matchesLines(of: new)
        private lazy var oldLines = old.lines(ranged: keepsLines)
        private lazy var lines = oldLines + new.lines(ranged: keepsLines)
        private lazy var size = LoomTextMorphSize(old_units: old.box.string.length, new_units: new.box.string.length, old_lines: oldLines.count, new_lines: lines.count - oldLines.count, keeps_lines: keepsLines)
        private lazy var edit = loom_text_morph_edit(units, units.count, lines, lines.count, size)

        init(old: Side, new: Side, shift: CGPoint, scale: CGFloat, space: CGColorSpace, curve: LoomCurve?) {
            (self.old, self.new, self.shift, self.scale, self.space, self.curve) = (old, new, shift, scale, space, curve)
            units = Array((old.box.string as String).utf16) + Array((new.box.string as String).utf16)
        }

        func letters(_ drawn: Drawn?) -> TextMorph? {
            func count(_ box: TextBox) -> Int { box.lines.reduce(0) { $0 + $1.glyphCount } }
            guard LoomGlyphAtlas.supports(old.box), LoomGlyphAtlas.supports(new.box), count(old.box) + count(new.box) <= maxGlyphs + maxGlyphs / 2 else { return nil }
            let kept = drawn.flatMap { $0.matches(old, scale: scale, space: space) ? $0.atlas : nil }
            guard case .atlas(let a) = kept.map(LoomGlyphAtlas.BuildResult.atlas) ?? old.atlas(scale: scale, space: space, limit: maxGlyphs),
                  case .atlas(let b) = new.atlas(scale: scale, space: space, limit: maxGlyphs - a.glyphs.count) else { return nil }
            return play(0, a, b, drawn: Drawn(side: new, ink: new.box.inkVersion, atlas: b, scale: scale, space: space))
        }

        func window() -> TextMorph? {
            guard keepsLines else { return nil }
            let redrawn = edit.redrawn, a = NSRange(redrawn.old_start..<redrawn.old_end), b = NSRange(redrawn.new_start..<redrawn.new_end)
            guard LoomGlyphAtlas.supports(old.box), LoomGlyphAtlas.supports(new.box), a.length + b.length <= maxGlyphs * 3,
                  let before = atlas(old, a, limit: maxGlyphs), let after = atlas(new, b, limit: maxGlyphs - (before.atlas?.glyphs.count ?? 0)),
                  let image = new.image(scale: scale, space: space) else { return nil }
            return play(1, before.atlas, after.atlas, pictures: (image, image))
        }

        func bands() -> TextMorph? {
            guard [old.box, new.box].allSatisfy({ $0.emojis.isEmpty && $0.spoilers.isEmpty && !$0.lines.isEmpty && $0.origins.count >= $0.lines.count }),
                  let b = new.image(scale: scale, space: space) else { return nil }
            let isKept = edit.lines.old_start == edit.lines.old_end, a = isKept ? nil : old.image(scale: scale, space: space)
            guard isKept || a != nil else { return nil }
            return play(2, nil, nil, pictures: (a ?? b, b))
        }

        private func atlas(_ side: Side, _ range: NSRange, limit: Int) -> (atlas: LoomGlyphAtlas?, Void)? {
            guard range.length > 0 else { return (nil, ()) }
            switch side.atlas(scale: scale, space: space, limit: limit, range: range) {
            case .atlas(let built): return (built, ())
            case .empty: return (nil, ())
            case .failed: return nil
            }
        }

        private func raster(_ side: Side, _ image: CGImage) -> LoomTextMorphRaster {
            LoomTextMorphRaster(width: image.width, height: image.height, scale: max(1, scale), outset_x: side.box.outset.width, outset_y: side.box.outset.height)
        }

        private func carets(windowed: Bool) -> [Double] {
            var carets = [Double](repeating: 0, count: units.count + lines.count)
            if windowed, !edit.whole {
                for (side, changed, start) in [(old, edit.lines.old_start..<edit.lines.old_end, 0), (new, edit.lines.new_start..<edit.lines.new_end, size.old_units + size.old_lines)] {
                    for index in changed {
                        let line = side.box.lines[index], range = line.characterRange
                        for unit in range.location...NSMaxRange(range) { carets[start + index + unit] = line.caret(at: unit).primary }
                    }
                }
            }
            return carets
        }

        private func play(_ mode: UInt32, _ a: LoomGlyphAtlas?, _ b: LoomGlyphAtlas?, pictures: (old: CGImage, new: CGImage)? = nil, drawn: Drawn? = nil) -> TextMorph? {
            let glyphs = (a?.glyphs ?? []) + (b?.glyphs ?? [])
            let letters = glyphs.map {
                LoomTextMorphLetter(unit: $0.location, line: $0.line, x: $0.ink.x, y: $0.ink.y, width: $0.frame.width, height: $0.frame.height, style: Int64($0.style))
            }
            let cells = glyphs.map {
                LoomTextMorphCell(x: $0.frame.minX, y: $0.frame.minY, width: $0.frame.width, height: $0.frame.height,
                                  part_x: $0.cell.minX, part_y: $0.cell.minY, part_width: $0.cell.width, part_height: $0.cell.height)
            }
            var fills: [LoomTextMorphFill] = [], colors: [CGColor] = []
            for (side, isNew) in [(old, false), (new, true)] where mode < 2 && side.isHosted {
                let at = side.at
                for (found, isBehind) in [(side.box.backgroundFills, true), (side.box.fills, false)] {
                    for fill in found {
                        let rect = fill.rect.offsetBy(dx: at.x, dy: at.y)
                        fills.append(LoomTextMorphFill(next: isNew, behind: isBehind, x: rect.minX, y: rect.minY, width: rect.width, height: rect.height))
                        colors.append(fill.color)
                    }
                }
            }
            var springs = false
            if case .spring = curve?.kind { springs = true }
            let change = LoomTextMorphChange(old_units: old.box.string.length, new_units: new.box.string.length, old_letters: a?.glyphs.count ?? 0, new_letters: b?.glyphs.count ?? 0,
                                             window: mode == 1 ? edit.redrawn : LoomTextWindow(), mode: mode, x: shift.x, y: shift.y, duration: curve?.duration ?? 0, delay: curve?.delay ?? 0,
                                             recolors: mode == 0 && !CFEqual(old.color, new.color), curved: curve != nil, springs: springs)
            let none = LoomTextMorphRaster(), carets = carets(windowed: mode == 1)
            var layers = [LoomTextMorphLayer](repeating: LoomTextMorphLayer(), count: glyphs.count * 2 + size.new_lines * 2 + maxGlyphs + TextMorph.maxBands * 2 + fills.count * (lines.count + 1))
            let plan = loom_text_morph_tracks(units, units.count, lines, lines.count, carets, carets.count, size,
                                              pictures.map { raster(mode == 2 ? old : new, $0.old) } ?? none, pictures.map { raster(new, $0.new) } ?? none,
                                              letters, letters.count, cells, cells.count, fills, fills.count, old.isHosted, change, &layers, layers.count)
            guard plan.total > 0 else { return nil }
            let container = LetterLayer(), outgoing = LetterLayer(), moving = LetterLayer(), incoming = LetterLayer()
            container.frame = new.bounds
            container.contentsScale = max(1, scale)
            for l in [outgoing, moving, incoming] {
                l.frame = container.bounds
                container.addSublayer(l)
            }
            LoomMacPlayMorph(outgoing, moving, incoming, container.contentsScale, layers, plan.count, a?.image, b?.image, pictures?.old, pictures?.new, colors,
                             curve.map { curve -> LoomMacCurve in { curve.animation(keyPath: $0, from: $1, to: $2) } })
            if plan.blur_out > 0 { blur(outgoing, from: 0, to: 2.5, duration: plan.blur_out) }
            if plan.blur_in > 0 { blur(incoming, from: 3, to: 0, duration: plan.blur_in) }
            let counts = Counts(moved: plan.moved, removed: plan.removed, inserted: plan.inserted, lines: plan.lines)
            return TextMorph(container: container, target: new.box.serial, size: new.bounds.size, total: plan.total, counts: counts, drawn: drawn)
        }

        private func blur(_ l: CALayer, from: CGFloat, to: CGFloat, duration: Double) {
            l.filters = [LoomBlur.filter(to)]
            l.add(LoomBlur.basic(from: from, to: to, duration: duration, timing: TextMorph.easeOut), forKey: LoomBlur.animationKey)
        }
    }

    func run(in layer: CALayer, _ done: @escaping () -> Void) {
        container.opacity = 0
        container.masksToBounds = true
        layer.addSublayer(container)
        let clock = CABasicAnimation("opacity", from: 1, to: 1, seconds: total)
        container.add(clock, forKey: "morph.clock")
        guard SnapshotReplay.time == nil else { return SnapshotReplay.queue.schedule(after: total, done) }
        LoomFrameCommit.afterAnimations(on: container, keys: ["morph.clock"], done)
    }

    func reveal(from height: CGFloat, curve: LoomCurve?) {
        guard abs(height - size.height) > 0.5 else { return }
        let slack: CGFloat = 8, reveal = CALayer()
        reveal.backgroundColor = CGColor(gray: 0, alpha: 1)
        reveal.anchorPoint = .zero
        reveal.frame = CGRect(x: -size.width, y: -slack, width: size.width * 3, height: size.height + slack)
        let from = NSValue(rect: CGRect(x: 0, y: 0, width: size.width * 3, height: height + slack)), to = NSValue(rect: reveal.bounds)
        reveal.add(curve?.animation(keyPath: "bounds", from: from, to: to) ?? CABasicAnimation("bounds", from: from, to: to, seconds: 0.2, curve: .init(name: .easeOut)), forKey: "bounds")
        container.mask = reveal
    }

    func finish() {
        guard !ended else { return }
        ended = true
        container.retireFromSuperlayer()
    }
}

final class LoomMorphingText: LoomInlineEmoji {
    private static let restKey = "morph.rest"
    private static let clear = CGContext(data: nil, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4, space: LoomRasterSpace.sRGB, bitmapInfo: LoomBitmap.bgra)?.makeImage()
    private(set) var shown: (side: TextMorph.Side, position: CGPoint)?
    private weak var layer: CALayer?
    private(set) var morph: TextMorph?

    func show(_ side: TextMorph.Side, in layer: CALayer, scale: CGFloat, space: CGColorSpace, curve: LoomCurve?, morphs: Bool, slides: Bool, plain: Bool) {
        let old = shown, place = layer.presentation()?.position ?? shown?.position ?? layer.position
        self.layer = layer
        shown = (side, layer.position)
        guard let old, old.side.box.string != side.box.string else {
            if let morph, morphs, plain, isEmpty, covers.isEmpty, morph.target == side.box.serial, morph.size == side.bounds.size {
                rest(layer, morph)
            } else {
                end()
            }
            return
        }
        let drawn = morph?.drawn
        end()
        guard morphs else { return }
        let by = CGPoint(x: place.x - layer.position.x, y: place.y - layer.position.y), near = max(old.side.bounds.width, side.bounds.width)
        let shift = slides || abs(by.x) > near || abs(by.y) > max(old.side.bounds.height, side.bounds.height) ? .zero : by
        guard plain, isEmpty, covers.isEmpty, !TextLayer.reducesMotion(), layer.superlayer != nil, !old.side.bounds.isEmpty, !side.bounds.isEmpty,
              let next = TextMorph.make(from: old.side, to: side, shift: shift, scale: scale, space: space, curve: curve, drawn: drawn) else {
            if let swap = LoomContentTransition.text("textMorph", from: old.side.box.string as String, to: side.box.string as String, reducesMotion: TextLayer.reducesMotion()) {
                layer.add(CATransition(swap), forKey: kCATransition)
            }
            return
        }
        morph = next
        next.reveal(from: old.side.bounds.height, curve: curve)
        next.run(in: layer) { [weak self, weak next] in
            if let self, let next, self.morph === next { self.end() }
        }
        rest(layer, next)
    }

    private func rest(_ layer: CALayer, _ morph: TextMorph) {
        guard let left = LoomFrameCommit.timeLeft(on: morph.container, keys: ["morph.clock"]) ?? (layer.animation(forKey: Self.restKey) == nil ? morph.total : nil) else { return }
        if layer.animation(forKey: Self.restKey) == nil {
            layer.add(CABasicAnimation("contents", from: Self.clear, to: Self.clear, seconds: left), forKey: Self.restKey)
        }
        for ink in layer.sublayers ?? [] where ink !== morph.container && ink.animation(forKey: Self.restKey) == nil {
            ink.add(CABasicAnimation("opacity", from: 0, to: 0, seconds: left), forKey: Self.restKey)
        }
    }

    func end() {
        guard let morph else { return }
        self.morph = nil
        LoomLayerTransaction.still {
            morph.finish()
            layer?.removeAnimation(forKey: Self.restKey)
            layer?.sublayers?.forEach { $0.removeAnimation(forKey: Self.restKey) }
        }
    }

    override func removeAll() {
        end()
        shown = nil
        super.removeAll()
    }
}

extension LoomView {
    public func textMorph(_ element: Element) -> (moved: Int, removed: Int, inserted: Int, lines: Int, duration: Double)? {
        guard let morph = rustPage?.textMorph(of: element), !morph.ended else { return nil }
        return (morph.counts.moved, morph.counts.removed, morph.counts.inserted, morph.counts.lines, morph.total)
    }
}

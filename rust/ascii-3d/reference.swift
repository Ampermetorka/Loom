let usesSystemRoot = CommandLine.arguments.contains("--system-root")
func cubeRoot(_ x: Float) -> Float { usesSystemRoot ? cbrt(x) : Float(cbrt(Double(x))) }

if CommandLine.arguments.contains("--benchmark") {
    benchmark()
    exit(0)
}

let file = FileHandle(forWritingAtPath: CommandLine.arguments[1])!

class XCTestCase {}
struct Missing: Error {}
var passed = 0, failed = 0, wrong = 0

func run(_ name: String, _ test: () throws -> Void) {
    let before = wrong
    do { try test() } catch { wrong += 1; print(name, error) }
    if wrong == before { passed += 1 } else { failed += 1; print("Failed:", name) }
}

func finish() {
    print("\(passed) Swift tests passed, \(failed) failed")
    if failed > 0 { exit(1) }
}

func check(_ line: UInt, _ message: () -> String, _ test: () throws -> Bool) {
    do { if try test() { return } } catch { print(error) }
    wrong += 1
    print("line \(line)", message())
}

func XCTAssertTrue(_ value: @autoclosure () throws -> Bool, _ message: @autoclosure () -> String = "", line: UInt = #line) {
    check(line, { message() }) { try value() }
}

func XCTAssertEqual<T: Equatable>(_ a: @autoclosure () throws -> T, _ b: @autoclosure () throws -> T,
                                  _ message: @autoclosure () -> String = "", line: UInt = #line) {
    check(line, { message() }) { try a() == b() }
}

func XCTAssertEqual<T: FloatingPoint>(_ a: @autoclosure () throws -> T, _ b: @autoclosure () throws -> T, accuracy: T,
                                      _ message: @autoclosure () -> String = "", line: UInt = #line) {
    check(line, { message() }) { try abs(a() - b()) <= accuracy }
}

func XCTAssertGreaterThan<T: Comparable>(_ a: @autoclosure () throws -> T, _ b: @autoclosure () throws -> T,
                                         _ message: @autoclosure () -> String = "", line: UInt = #line) {
    check(line, { message() }) { try a() > b() }
}

func XCTAssertLessThan<T: Comparable>(_ a: @autoclosure () throws -> T, _ b: @autoclosure () throws -> T,
                                      _ message: @autoclosure () -> String = "", line: UInt = #line) {
    check(line, { message() }) { try a() < b() }
}

func XCTUnwrap<T>(_ value: @autoclosure () throws -> T?) throws -> T {
    guard let value = try value() else { throw Missing() }
    return value
}

struct Record {
    var data = Data()

    mutating func word(_ v: UInt32) {
        withUnsafeBytes(of: v.littleEndian) { data.append(contentsOf: $0) }
    }

    mutating func int(_ v: Int) { word(UInt32(v)) }
    mutating func flag(_ v: Bool) { word(v ? 1 : 0) }
    mutating func float(_ v: Float) { word(v.bitPattern) }
    mutating func color(_ v: UInt32?) { flag(v != nil); word(v ?? 0) }
    mutating func range(_ v: SIMD2<Float>?) { flag(v != nil); float(v?.x ?? 0); float(v?.y ?? 0) }

    mutating func array<T>(_ values: [T]) {
        int(values.count)
        values.withUnsafeBytes { data.append(contentsOf: $0) }
    }

    mutating func frame(_ f: AsciiInput3D, _ g: AsciiGlyphSet) {
        for v in [f.width, f.height, f.cols, f.rows, f.cellWidth, f.cellHeight, f.fineLevel] { int(v) }
        float(f.time)
        word(f.background)
        word(f.fogColor)
        for count in [g.ramp.count, g.water.count, g.grass.count, g.stars.count] { int(count) }
        let c = f.config
        flag(c.crisp)
        int(c.levels)
        float(c.vignette)
        flag(c.edges)
        flag(c.animate)
        for v in [c.stars, c.hueShift, c.shade, c.exposure, c.edgeThreshold, c.glow, c.quiet,
                  c.outline, c.focus, c.groundDim, c.aerial] { float(v) }
        range(c.fog)
        range(c.aerialRange)
        color(c.background)
        color(c.horizon)
        color(c.fogColor)
        color(c.outlineColor)
        array(c.palette)
        array(f.sets)
        array(f.tints)
        array(f.fineRects)
        array(f.pixels)
        array(f.info)
        array(f.depth)
    }

    mutating func cells(_ values: [AsciiCell3D]) {
        array(values)
    }
}

extension AsciiCells3D {
    mutating func capture(_ f: AsciiInput3D, glyphs: AsciiGlyphSet) -> [AsciiCell3D] {
        let cells = analyze(f, glyphs: glyphs)
        let detail = refine(f, glyphs: glyphs, parent: cells)
        var edges: [UInt8] = []
        if !cells.isEmpty && (f.config.edges || f.config.outline > 0) {
            var search = AsciiEdges3D(f)
            search.find(into: &edges)
        }
        var record = Record()
        record.word(0)
        record.frame(f, glyphs)
        record.array(edges)
        record.cells(cells)
        record.cells(detail)
        file.write(record.data)
        return cells
    }
}

extension AsciiImage3D {
    func capture(width: Int, height: Int, pixels: inout [UInt8]) {
        compose(width: width, height: height, pixels: &pixels)
        var record = Record()
        record.word(1)
        record.frame(frame, atlas.glyphs)
        record.int(width)
        record.int(height)
        record.array(atlas.alpha)
        record.flag(fine != nil)
        if let fine {
            record.int(fine.slot.x)
            record.int(fine.slot.y)
            record.array(fine.alpha)
        }
        record.cells(coarse)
        record.cells(detail)
        record.array(pixels)
        file.write(record.data)
    }
}

func randomImages() {
    var random = AsciiRandom(state: 1731)
    var analyzer = AsciiCells3D()
    for k in 0..<500 {
        let cols = 1 + random.below(8), rows = 1 + random.below(5)
        var f = asciiFrame(&random, cols: cols, rows: rows, width: cols * 5, height: rows * 7)
        f.cellWidth = 4 + random.below(12)
        f.cellHeight = 6 + random.below(12)
        f.config.crisp = k % 2 == 0
        f.config.levels = k % 3 == 1 ? 2 + random.below(63) : 0
        f.config.vignette = k % 5 == 0 ? 0 : random.unit()
        f.fineLevel = 1 + random.below(4)
        f.fineRects = [F4(0, 0, Float(cols), Float(rows))]
        for i in f.info.indices {
            f.info[i].y = UInt8((i / f.width / 7 + i % f.width / 5 + k) % 8)
        }
        func masks(_ w: Int, _ h: Int) -> AsciiMasks3D {
            AsciiMasks3D(slot: SIMD2(w,h), config: f.config) { text, w, h, _ in
                let scalar = Int(text.unicodeScalars.first?.value ?? 0)
                return (0..<w*h).map { i in UInt8(truncatingIfNeeded: i * 13 + scalar * 7) }
            }
        }
        let atlas = masks(f.cellWidth, f.cellHeight)
        let fine = f.fineLevel > 1 ? masks(max(2, f.cellWidth / f.fineLevel), max(2, f.cellHeight / f.fineLevel)) : nil
        let coarse = analyzer.capture(f, glyphs: atlas.glyphs)
        let detail = analyzer.refine(f, glyphs: fine?.glyphs ?? atlas.glyphs, parent: coarse)
        let image = AsciiImage3D(frame: f, atlas: atlas, coarse: coarse, fine: fine, detail: detail)
        var pixels: [UInt8] = []
        let w = cols * f.cellWidth - random.below(f.cellWidth)
        let h = rows * f.cellHeight - random.below(f.cellHeight)
        image.capture(width: w, height: h, pixels: &pixels)
    }
}

func randomTables() {
    var r = AsciiRandom(state: 0xa5c113d)
    var analyzer = AsciiCells3D()
    for k in 0..<3000 {
        let cols = 1 + r.below(8), rows = 1 + r.below(6)
        let width = k % 3 == 0 ? cols * 6 : cols + r.below(32)
        let height = k % 3 == 0 ? rows * 8 : rows + r.below(24)
        var f = asciiFrame(&r, cols: cols, rows: rows, width: width, height: height)
        f.cellWidth = 2 + r.below(18)
        f.cellHeight = 2 + r.below(26)
        f.fineLevel = 1 + r.below(4)
        f.fineRects = [F4(0, 0, Float(cols), Float(rows))]
        f.time = r.unit() * 32
        f.background = UInt32(r.below(1 << 24))
        f.fogColor = UInt32(r.below(1 << 24))
        if k % 2 == 0 { f.sets = [AsciiNodeSets.defaults]; f.tints = [] }
        if k % 5 != 0 {
            for i in f.info.indices {
                f.info[i].y = k % 3 == 1 ? UInt8(k % 8) : UInt8((i / width + i % width / 3 + k) % 8)
                if k % 13 == 0 { f.info[i].x = 255 }
            }
        }
        if k % 7 == 0 {
            for i in f.info.indices {
                let gray = k % 14 == 0 ? UInt8(15) : UInt8(241)
                for j in 0..<3 { f.pixels[i*4+j] = gray }
            }
        }
        f.config.edges = k % 4 != 0
        if k % 3 != 0 {
            f.config.animate = r.below(2) == 1
            f.config.edgeThreshold = max(0.02, r.unit())
            f.config.stars = r.unit() * 0.25
            f.config.shade = r.unit()
            f.config.exposure = 0.05 + r.unit() * 3
            f.config.glow = r.unit() * 4
            f.config.quiet = r.unit()
            f.config.focus = r.unit()
            f.config.groundDim = r.unit()
            f.config.hueShift = r.unit()
            f.config.aerial = r.unit()
            if k % 2 == 0 { f.config.fog = SIMD2(2, 18); f.config.horizon = 0xff8040 }
            if k % 5 == 1 { f.config.outline = r.unit(); f.config.outlineColor = 0xbada55 }
            if k % 5 == 2 { f.config.palette = (0..<16).map { _ in UInt32(r.below(1 << 24)) } }
        }
        let g = AsciiGlyphSet(config: f.config) { _ in k % 23 != 0 }
        _ = analyzer.capture(f, glyphs: g)
    }
}

func captureEdges(_ f: AsciiInput3D) -> [UInt8] {
    var analyzer = AsciiCells3D()
    _ = analyzer.capture(f, glyphs: AsciiGlyphSet(config: f.config) { _ in true })
    return asciiEdges(f)
}

func unusualTables() {
    var r = AsciiRandom(state: 173)
    var analyzer = AsciiCells3D()
    let glyphs = AsciiGlyphSet(config: Ascii3DConfig()) { _ in true }
    for width in [1, 3, 4, 5, 31, 16384] {
        var f = asciiFrame(&r, cols: width, rows: 1, width: width, height: 1)
        f.cellWidth = 32
        f.cellHeight = 48
        f.time = .nan
        for i in f.depth.indices where i % 4 == 0 { f.depth[i] = [.nan, .infinity, -.infinity][(i / 4) % 3] }
        _ = analyzer.capture(f, glyphs: glyphs)
    }
    for k in 0..<10 {
        var f = asciiFrame(&r, cols: 1, rows: 1, width: 2, height: 1)
        switch k {
        case 0: f.width = 0; f.pixels = []; f.depth = []; f.info = []
        case 1: f.height = 0
        case 2: f.width = 16385
        case 3: f.rows = 1000000
        case 4: f.cols = 0
        case 5: f.info.removeLast()
        case 6: f.depth = []
        case 7: f.cellHeight = 0
        case 8: f.config.edges = false; f.depth = []
        default: f.pixels.append(0)
        }
        _ = analyzer.capture(f, glyphs: glyphs)
    }
}

randomTables()
randomImages()
unusualTables()

func layouts(extra: [Float]) {
    var r = AsciiRandom(state: 6023)
    let names = ["stars", "hueShift", "shade", "exposure", "edgeThreshold", "glow", "vignette",
                 "quiet", "focus", "groundDim", "aerial", "levels"]
    for i in 0..<(1024 + extra.count) {
        let pairs = i < 3 || i % 3 != 1
        var cell = [r.unit() * 48, r.unit() * 56]
        var view = SIMD2(1 + r.below(4096), 1 + r.below(4096))
        var scale = r.unit() * 4 - 0.1
        var budget = 1 << (18 + r.below(10))
        switch i {
        case 0: cell = [6, 10]; view = SIMD2(16384, 16384); scale = 1; budget = 1 << 18
        case 1: cell = [6, 10]; view = SIMD2(2048, 2048); scale = 0.01; budget = 4 << 20
        case 2: cell = [4, 16]; view = SIMD2(2000, 2048); scale = 0.5; budget = (24 << 20) - 2000 * 2048 * 4
        case 3: scale = .nan
        case 4: budget = 0
        case 5: view.x = 0
        default: break
        }
        var values = (0..<names.count).map { _ in r.unit() * 3 - 0.75 }
        values[11] = Float(r.below(128))
        if i % 5 == 1 { values[i % 11] = .nan }
        if i > 3, i % 7 == 2 { cell[0] = .infinity }
        func scalar(_ v: Float) -> Scalar { Scalar(asDouble: Double(v)) }
        func list(_ a: [Float]) -> Scalar { Scalar(asList: a.map(scalar)) }
        var near = r.unit() * 200000, far = r.unit() * 100000
        if i >= 1024 {
            near = extra[i - 1024]
            far = near
            values = Array(repeating: near, count: names.count)
        }
        var fields = Dictionary(uniqueKeysWithValues: zip(names, values.map(scalar)))
        fields["cell"] = pairs ? list(cell) : scalar(cell[0])
        fields["fog"] = list([near, far])
        fields["aerialRange"] = list([far, near])
        let c = Ascii3DConfig(numbers: fields)
        var record = Record()
        record.word(2)
        record.flag(pairs)
        record.array(cell + values + [near, far])
        record.array([c.cell.x, c.cell.y, c.stars, c.hueShift, c.shade, c.exposure, c.edgeThreshold, c.glow,
                      c.vignette, c.quiet, c.focus, c.groundDim, c.aerial, Float(c.levels),
                      c.fog!.x, c.fog!.y, c.asciiAerialRange.x, c.asciiAerialRange.y])
        record.int(view.x)
        record.int(view.y)
        record.float(scale)
        record.int(budget)
        let grid = AsciiGrid3D.desktop(drawable: view, scale: scale, config: c, budget: budget)
        record.flag(grid != nil)
        if let grid {
            for v in [grid.cellPixels, grid.grid, grid.sceneSize] { record.int(v.x); record.int(v.y) }
            let m = AsciiGrid3D.projection(gridPixels: grid.gridPixels, view: view)
            record.array([m.columns.0, m.columns.1, m.columns.2, m.columns.3])
            var rects = [F4(0, 0, .nan, 1)]
            for _ in 0..<35 {
                let x = r.unit() - 0.1, y = r.unit() - 0.05
                rects.append(F4(x, y, x + r.unit() * 0.25, y + r.unit() * 0.18))
            }
            record.array(rects)
            record.array(AsciiGrid3D.fineCellRects(cellPixels: grid.cellPixels, grid: grid.grid, rects, target: view))
        }
        file.write(record.data)
    }
}

layouts(extra: [-0.0])

func customGlyphTables() {
    var r = AsciiRandom(state: 598)
    var analyzer = AsciiCells3D()
    for k in 0..<256 {
        let w = 1 + r.below(30), h = 1 + r.below(16)
        var f = asciiFrame(&r, cols: 1 + r.below(w), rows: 1 + r.below(h), width: w, height: h)
        f.config.ramp = String(" abcdefghijklmnopqrstuvw".prefix(1 + r.below(24)))
        f.config.water = String(" ≈~-=+,.".prefix(1 + r.below(8)))
        f.config.grass = String(" .,!;|/+".prefix(1 + r.below(8)))
        f.config.edges = k % 2 == 0
        f.config.outline = k % 5 == 0 ? 0.75 : 0
        f.config.stars = 0.25
        f.sets = []
        f.tints = []
        for i in f.info.indices {
            let row = i / w
            let x = i % w
            if row > 0, row % 6 != 0 {
                for c in 0..<4 { f.pixels[i * 4 + c] = f.pixels[(i - w) * 4 + c] }
            }
            f.info[i].y = UInt8(k % 8)
            f.info[i].z = 255
            if k % 9 == 0 { f.info[i].x = 255 }
            if k % 7 == 0 { f.depth[i] = 0.4 + Float(x) * 0.01 + Float(row) * 0.004142 }
        }
        let g = AsciiGlyphSet(config: f.config) { ch in ch != "·" && ch != "!" }
        _ = analyzer.capture(f, glyphs: g)
    }
}

customGlyphTables()

func rasterSamples() {
    var analyzer = AsciiCells3D()
    let glyphs = AsciiGlyphSet(config: Ascii3DConfig()) { _ in true }
    func check(_ pixels: [UInt8], _ depth: [Float], _ info: [SIMD4<UInt8>]) {
        let f = AsciiInput3D(width: depth.count, height: 1, cols: 1, rows: 1, pixels: pixels,
                             depth: depth, info: info, config: Ascii3DConfig())
        _ = analyzer.capture(f, glyphs: glyphs)
    }
    check([255, 0, 0, 255, 0, 0, 255, 255], [0.5, 0.5], [.zero, .zero])
    check([0, 255, 0, 255], [0.25], [SIMD4(128, 3, 0, 189)])
    check([128, 0, 0, 255], [1], [SIMD4(255, 0, 0, 128)])
    check([255, 255, 255, 255], [0.6875], [SIMD4(73, 0, 0, 197)])
}

rasterSamples()

func hueShift(_ strength: Float) {
    var f = AsciiInput3D(width: 1, height: 1, cols: 1, rows: 1, pixels: [234, 25, 132, 255],
                         depth: [0.5], info: [SIMD4(42, 0, 0, 128)], config: Ascii3DConfig())
    f.config.hueShift = strength
    var analyzer = AsciiCells3D()
    _ = analyzer.capture(f, glyphs: AsciiGlyphSet(config: f.config) { _ in true })
}

func plainPixel(exposure: Float) {
    var f = AsciiInput3D(width: 1, height: 1, cols: 1, rows: 1, pixels: [234, 25, 132, 255],
                         depth: [0.5], info: [SIMD4(42, 4, 0, 128)], config: Ascii3DConfig())
    f.cellWidth = 1
    f.cellHeight = 1
    f.sets[0].x = exposure
    let atlas = AsciiMasks3D(slot: SIMD2(1, 1), config: f.config) { _, _, _, _ in [255] }
    let cell = AsciiCell3D(ink: .zero, paper: .zero, glyph: 0, mode: 1)
    let image = AsciiImage3D(frame: f, atlas: atlas, coarse: [cell], fine: nil, detail: [])
    var pixels: [UInt8] = []
    image.capture(width: 1, height: 1, pixels: &pixels)
}

hueShift(.nan)
hueShift(0.375)
plainPixel(exposure: Float(bitPattern: 0x7fc00073))

func benchmark() {
    let args = CommandLine.arguments
    let width = Int(args[1])!, height = Int(args[2])!, cols = Int(args[3])!, rows = Int(args[4])!
    let noise = args[5] == "noise"
    let count = width * height
    var f = AsciiInput3D(width: width, height: height, cols: cols, rows: rows,
                         pixels: [UInt8](repeating: 255, count: count * 4),
                         depth: [Float](repeating: 1, count: count),
                         info: [SIMD4<UInt8>](repeating: .zero, count: count), config: Ascii3DConfig())
    var state: UInt32 = 123
    for y in 0..<height {
        for x in 0..<width {
            let i = y * width + x
            state = state &* 1664525 &+ 1013904223
            let surface = ((x + y / 3) / 111 + y / 73) % 6
            let sky = y < height / 5
            f.pixels[i * 4] = UInt8(truncatingIfNeeded: noise ? Int(state >> 24) : (x / 5 + surface * 25))
            f.pixels[i * 4 + 1] = UInt8(truncatingIfNeeded: noise ? Int(state >> 16) : y / 4 + surface * 21)
            f.pixels[i * 4 + 2] = UInt8(truncatingIfNeeded: noise ? Int(state >> 8) : 180 - surface * 20 + x / 16)
            let depth = noise ? Int(state & 255) : sky ? 255 : 40 + surface * 36 + y / 64
            let facing = noise ? Int((state >> 16) & 255) : 40 + surface * 30 + x / 48
            f.depth[i] = Float(depth) / 255
            f.info[i] = SIMD4(UInt8(depth), sky ? 0 : UInt8(surface == 3 ? 0 : surface), 0, UInt8(facing))
        }
    }
    let atlas = AsciiMasks3D(slot: SIMD2(f.cellWidth, f.cellHeight), config: f.config) { text, w, h, _ in
        let scalar = Int(text.unicodeScalars.first?.value ?? 0)
        return (0..<w*h).map { i in
            if text == " " || i % w == 0 || i < w || i >= (h - 1) * w { return UInt8(0) }
            return UInt8(truncatingIfNeeded: i * 13 + scalar * 7)
        }
    }
    try! Data(atlas.alpha).write(to: URL(fileURLWithPath: args[7]))
    var analyzer = AsciiCells3D()
    var samples: [UInt64] = [], drawing: [UInt64] = []
    var pixels: [UInt8] = []
    var checksum = 0
    for run in 0..<5 {
        let start = DispatchTime.now().uptimeNanoseconds
        let result = analyzer.analyze(f, glyphs: atlas.glyphs)
        let middle = DispatchTime.now().uptimeNanoseconds
        let image = AsciiImage3D(frame: f, atlas: atlas, coarse: result, fine: nil, detail: [])
        image.compose(width: cols * f.cellWidth, height: rows * f.cellHeight, pixels: &pixels)
        let end = DispatchTime.now().uptimeNanoseconds
        if run >= 2 {
            samples.append(middle - start)
            drawing.append(end - middle)
        }
        checksum += result[(run * 743 + result.count / 2) % result.count].glyph
        checksum += Int(pixels[(run * 557 + pixels.count / 2) % pixels.count])
        if run == 4 {
            let status = try! String(contentsOfFile: "/proc/self/status", encoding: .utf8)
            let line = status.split(separator: "\n").first { $0.hasPrefix("VmHWM:") }!
            let peak = Int(line.split(whereSeparator: { $0.isWhitespace })[1])!
            try! result.withUnsafeBytes { try Data($0).write(to: URL(fileURLWithPath: args[6])) }
            try! Data(pixels).write(to: URL(fileURLWithPath: args[6] + ".rgba"))
            print(samples.sorted()[1], drawing.sorted()[1], peak, checksum)
        }
    }
}

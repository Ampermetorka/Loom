#if LOOM_CAPTURE && LOOM_PORTABLE
import CLoomHost
import Foundation
import LoomCompiler
import LoomCore
import LoomRenderer
@_spi(LoomDesktop) import LoomTools
import LoomUI

enum DesktopDocumentTests {
    private static var active = false
    private static var renderFrame: ((Float, Float, Float, Double) -> Void)?

    private static func withHost<T>(scale: Double, picture: URL? = nil, size: CGSize? = nil, _ body: @escaping () throws -> T) throws -> T {
        guard !active else { throw Failure("a desktop test run is already active") }
        active = true
        defer { active = false }
        var result: T?
        try ScreenCheck.host(scale: picture == nil ? scale : 1, picture: picture, size: size ?? CGSize(width: 16, height: 16), frame: { DesktopDocumentTests.renderFrame?($0, $1, $2, $3) }) {
            guard result == nil else { return false }
            result = try body()
            return picture != nil
        }
        guard let result else { throw Failure("could not start the headless desktop test host") }
        return result
    }

    private static func prepare(_ screen: URL, options: Options, width: Double? = nil) throws -> (document: Document, registry: LoomLibraries, scenario: LoomScenario, options: Options) {
        let prelude = try Prelude.cached(options.prelude)
        let registry = try LoomPortableCheck.fixtureRegistry(for: screen, base: options.drive ? prelude.withoutDialogs : prelude.libraries)
        let document = try Screen.compile(screen, prelude: prelude, registry: registry)
        var scenario = try LoomScenarioFile.load(beside: screen).resolve(options.scenario)
        try LoomTestState.validateWidth(width)
        scenario.width = width ?? scenario.width
        return (document, registry, scenario, options)
    }

    static func jsonString(_ object: Any) throws -> String {
        let data = try JSONSerialization.data(withJSONObject: object, options: [.sortedKeys])
        return String(decoding: data, as: UTF8.self)
    }

    private static func capture(_ file: URL, _ width: Float, _ height: Float, _ scale: Float) -> Bool {
        loom_host_capture(file.path, width, height, scale, { w, h, s, t in DesktopDocumentTests.renderFrame?(w, h, s, t) },
                          { _, _, _, _, _, _ in }, { _, _, _, _, _, _ in }, { _, _, _ in }, { _ in false })
    }

    static func drive(_ file: URL, options: Options) throws {
        let prepared = try prepare(file, options: options)
        var (scenario, moves) = try LoomScreenDriver.open(prepared.scenario)
        let data = options.checkData?.first
        if data == "long" {
            scenario = ScreenPictureSet.Variant(dark: scenario.theme == "dark", wide: false, long: true, rtl: scenario.rightToLeft).scenario(scenario, document: prepared.document)
        } else if let data {
            guard ["none", "many"].contains(data) else { throw Failure("expected none, many or long") }
            scenario.state = CheckData.state(data, document: prepared.document, mock: scenario.state, many: 12).state
        }
        var shown: DesktopTestScreen?
        renderFrame = options.out == nil ? nil : { _, _, _, _ in shown?.update() }
        defer { renderFrame = nil }
        let size = try options.out.map { _ in try LoomTestState(scenario, for: prepared.document, registry: prepared.registry, recordCalls: false).size(for: prepared.document) }
        try withHost(scale: options.scale, picture: options.out, size: size) {
            let session = try DesktopTestScreen(prepared.document, registry: prepared.registry, scenario: scenario, options: options, moves: moves)
            shown = session
            let screen = session.screen
            if data == "long" { screen.environment.strings = screen.environment.strings.mapValues(ScreenPictureSet.Variant.longer) }
            if moves { screen.painter.watch = DrawingWatch() }
            try LoomScreenDriver.run(session, inspect: { screen.elementInspector() }, sample: { screen.painter.watch?.samples ?? [:] }) { target in
                let visible = screen.reach(target).visibleFrame
                let hit = screen.hit(CGPoint(x: visible.midX, y: visible.midY)) { $0 === target || Screen.interactive($0) }
                guard let found = hit?.element else { return true }
                return !sequence(first: found, next: \.parent).contains { $0 === target }
            }
        }
    }

    static func query(_ screen: URL, predicate: String, options: Options) throws -> [String: Any] {
        try withHost(scale: options.scale) {
            let prepared = try prepare(screen, options: options, width: options.width)
            let session = try DesktopTestScreen(prepared.document, registry: prepared.registry, scenario: prepared.scenario, options: prepared.options)
            try session.playScenario()
            let rows = session.screen.elementInspector().inspectionOfEverything()
            return try LoomElementIndex(rows).query(predicate, tokens: options.tokens ?? LoomTestState.queryTokens)
        }
    }

    static func previews(_ screen: URL?, variantsText: String, options: Options) throws -> [String: Any] {
        guard !active, renderFrame == nil else { throw Failure("a desktop test run is already active") }
        let variants = try LoomPreviewSheet.decodeVariants(variantsText), prelude = try Prelude.cached(options.prelude)
        let source: String, scenarios: LoomScenarioFile?, registry: LoomLibraries, baseOptions: Options
        if let screen {
            source = try String(contentsOf: screen, encoding: .utf8)
            scenarios = try LoomScenarioFile.load(beside: screen)
            registry = try LoomPortableCheck.fixtureRegistry(for: screen, base: prelude.libraries)
            baseOptions = options
        } else if let contractsFile = options.contracts, let componentName = options.component,
                  let contract = try LoomHostProfileFile.loadContracts(contractsFile, selecting: componentName)[componentName] {
            source = try LoomComponentContracts.probe(contract).0
            scenarios = nil
            registry = prelude.libraries
            var synthetic = try Options([contractsFile.path])
            synthetic.prelude = options.prelude
            baseOptions = synthetic
        } else {
            throw Failure("--previews requires a screen or --component with --contracts")
        }
        let candidates = try LoomPreviewSheet.candidates(variants, source: source, scenarios: scenarios, skins: [], edit: LoomPortableAST.apply)
        let tempDir = FileManager.default.temporaryDirectory.appendingPathComponent("loom-previews-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: tempDir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: tempDir) }
        var compiled: [String: Document] = [:]
        return try LoomPreviewSheet.assemble(candidates, output: options.out, capture: { index, candidate, pixels in
            let document: Document
            if let cached = compiled[candidate.source] {
                document = cached
            } else {
                document = try screen.map { try Screen.compile($0, prelude: prelude, source: candidate.source, registry: registry) }
                    ?? LoomCompiler.compile(candidate.source, prelude: prelude.text, libraries: registry)
                compiled[candidate.source] = document
            }
            let size = try LoomTestState(candidate.scenario, for: document, registry: registry, recordCalls: false).size(for: document)
            guard PreviewSheetLayout.fits(size, scale: candidate.scale, after: pixels) else { throw Failure("Preview exceeds 16 megapixels or cannot render") }
            let tileURL = tempDir.appendingPathComponent("tile-\(index).png"), captureScale = max(1.0, Double(candidate.scale))
            var tileOptions = baseOptions
            (tileOptions.scale, tileOptions.isFixture) = (captureScale, true)
            var session: DesktopTestScreen?, rows: [[String: Any]] = [], captureError: Error?
            (GlassHost.capturing, PressFades.areInstant) = (true, true)
            renderFrame = { width, height, scale, _ in
                guard captureError == nil else { return }
                do {
                    if session == nil {
                        let created = try DesktopTestScreen(document, registry: registry, scenario: candidate.scenario, options: tileOptions, recordCalls: false)
                        try created.playScenario()
                        rows = created.screen.elementInspector().inspectionOfEverything()
                        session = created
                    }
                    session?.screen.frame(CGSize(width: Double(width), height: Double(height)), scale: Double(scale), time: session?.test.seconds ?? 0)
                } catch { captureError = error }
            }
            let ok = capture(tileURL, Float(size.width), Float(size.height), Float(captureScale))
            (renderFrame, GlassHost.capturing, PressFades.areInstant) = (nil, false, false)
            if let captureError { throw captureError }
            guard ok, FileManager.default.fileExists(atPath: tileURL.path) else { throw Failure("Preview exceeds 16 megapixels or cannot render") }
            let tilePixels = PreviewSheetLayout.Pixels(width: max(1, Int((size.width * candidate.scale).rounded())), height: max(1, Int((size.height * candidate.scale).rounded())))
            return LoomPreviewSheet.CapturedTile(image: tileURL, pixels: tilePixels, label: LoomPreviewSheet.tileLabel(for: candidate, size: size), rows: rows)
        }, compose: { tiles, layout in
            let sheetURL = tempDir.appendingPathComponent("sheet.png")
            var imageIDs: [UInt32] = [], sheetTypesetter: Typesetter?, sheetError: Error?
            defer { for id in imageIDs where id != 0 { loom_image_close(id) } }
            renderFrame = { width, height, _, _ in
                guard sheetError == nil else { return }
                do {
                    if imageIDs.isEmpty { imageIDs = tiles.map { loom_image_open($0.image.path) } }
                    if sheetTypesetter == nil {
                        sheetTypesetter = Typesetter(palette: try Palette(file: nil, name: "Night"), images: try Images(icons: nil, media: nil))
                    }
                    loom_quad(0, 0, width, height, 0, 0, 0, 0, Ink(0.14, 0.14, 0.14, 1).packed, 0, 0)
                    let canvas = Canvas.empty, face = Face(family: "", size: 12, weight: 500), white = Ink(1, 1, 1, 1)
                    for (index, tile) in tiles.enumerated() {
                        let labelRect = layout.topDownLabel(index)
                        if let block = sheetTypesetter?.oneLine(tile.label, face, white, width: Double(labelRect.width)) {
                            canvas.text(block, x: Double(labelRect.minX), y: Double(labelRect.minY), width: Double(labelRect.width), align: .start)
                        }
                        let picRect = layout.topDownPicture(index), id = index < imageIDs.count ? imageIDs[index] : 0
                        if id != 0 {
                            _ = loom_image_paint(id, 0, Float(picRect.minX), Float(picRect.minY), Float(picRect.width), Float(picRect.height),
                                                 Float(picRect.minX), Float(picRect.minY), Float(picRect.width), Float(picRect.height), 0, 0, 0, 0, 0, 1, 1, nil)
                        }
                    }
                } catch { sheetError = error }
            }
            let captured = capture(sheetURL, Float(layout.width), Float(layout.height), 1)
            renderFrame = nil
            if let sheetError { throw sheetError }
            return captured ? (try? Data(contentsOf: sheetURL)) : nil
        })
    }
}

private final class DesktopTestScreen: LoomTestScreen {
    let test: LoomTestState
    let screen: Screen
    let scale: Double
    var runtime: LoomRustSession { screen.runtime }

    init(
        _ document: Document,
        registry: LoomLibraries,
        scenario: LoomScenario,
        options: Options,
        moves: Bool = false,
        recordCalls: Bool = true
    ) throws {
        let test = try LoomTestState(scenario, for: document, registry: registry, recordCalls: recordCalls)
        self.test = test
        scale = options.scale
        var settings = options
        settings.size = test.size(for: document)
        var values = Scenario()
        (values.state, values.strings, values.theme, values.direction) = (scenario.state, scenario.strings, scenario.theme, scenario.direction)
        let fixture = Screen.Fixture(
            document: document,
            scenario: values,
            registry: registry,
            libraries: { test.libraries($0, for: document) },
            prepare: { test.installClocks(on: $0) },
            keepsSizeSlots: true, moves: moves && !LoomStandardLibrary.reduceMotion
        )
        screen = try Screen(settings, state: [:], fixture: fixture)
        screen.clock.uptime = { test.seconds }
        screen.emitted = { name, args in
            test.record(name, args)
            return true
        }
        update()
    }

    func update() {
        screen.frame(screen.initialSize, scale: scale, time: test.seconds)
        screen.wakeForReading()
    }

    func settle() {
        _ = RunLoop.current.run(mode: .default, before: .distantPast)
        update()
    }

    private static let advice = LoomElementReach.Advice(outside: "scroll to it with scroll(…) or set width and height in the mock file",
                                                        clipped: "scroll to it with scroll(…, id:)")

    func pinShift(_ element: Element) -> CGFloat { screen.pinShift(element) }
    func isVisible(_ element: Element) -> Bool { screen.reach(element).isVisible }
    func hiddenReason(_ element: Element) -> String? { screen.reach(element).hiddenReason(Self.advice) }
    func tapProblem(_ element: Element) -> String? { screen.reach(element).tapProblem(Self.advice, responds: Screen.interactive) }

    func tap(_ element: Element, at local: CGPoint?) -> Bool {
        guard isVisible(element) else { return false }
        if element.kind == .button && element.style.disabled || screen.isBusy(element) { return true }
        guard Screen.interactive(element) else { return element.style.disabled }
        let point = local ?? CGPoint(x: element.frame.width / 2, y: element.frame.height / 2)
        screen.activate(element, point, screen.window(element).apply(point), 0)
        return true
    }

    func enter(_ text: String, into element: Element) -> Bool {
        if !element.style.secretField.isEmpty { return screen.type(text, intoSecretField: element) }
        return runtime.write(.string(element.style.text + text), to: element)
    }

    func scroll(_ element: Element, by distance: Double) { _ = screen.scrollFixture(element, by: distance) }

    func openMenu(of element: Element, at local: CGPoint?) -> Bool { screen.openMenu(of: element, at: local) }

    func focus(on element: Element) { screen.focus(on: element) }

    func press(_ key: String) -> Bool { screen.press(key) }

    func select(_ index: Int, in element: Element) -> Bool { screen.select(index, in: element) }

    func move(_ element: Element, to index: Int) -> String? { screen.move(element, to: index) }
}
#endif

import Foundation
@_spi(LoomDesktop) import LoomCompiler
import LoomCore
import LoomRenderer
@_spi(LoomDesktop) import LoomTools

private final class ScreenOrigin {
    let options: Options
    let steps: [Options.Step]
    let mock: LoomMockSession

    init(_ options: Options, _ scenario: Scenario, _ mock: LoomMockSession) throws {
        (self.options, self.mock) = (options, mock)
        steps = options.isFixture ? try scenario.steps() : []
    }
}

extension Screen {
    struct Fixture {
        let document: Document
        let scenario: Scenario
        let registry: LoomLibraries
        let libraries: (LoomLibraries) -> LoomLibraries
        let prepare: (LoomRustSession) -> Void
        var keepsSizeSlots = false
        var moves = false

        var probe: Probe { Probe(libraries: libraries, prepare: prepare, keepsSizeSlots: keepsSizeSlots, moves: moves) }
    }

    private var loaded: ScreenOrigin? { origin as? ScreenOrigin }
    var options: Options? { loaded?.options }
    var fixtureSteps: [Options.Step] { loaded?.steps ?? [] }

    static func load(_ options: Options, prelude: Prelude) throws -> Document {
        guard let url = options.screen else { throw Failure(Options.usage) }
        let path = LoomScreenBuild.sourceFile(url).path
        do {
            return try compile(url, prelude: prelude)
        } catch let error as CompileError {
            throw Failure("\(error.file ?? path):\(error.line):\(error.column): \(error.message)")
        } catch {
            throw Failure("\(path): \(error.localizedDescription)")
        }
    }

    static func compile(_ url: URL, prelude: Prelude, source text: String? = nil, registry: LoomLibraries? = nil) throws -> Document {
        let source = try text ?? String(contentsOf: url, encoding: .utf8)
        let file = LoomScreenBuild.sourceFile(url)
        let folder = file.deletingLastPathComponent()
        let root = LoomScreenBuild.moduleRoot(from: folder)
        return try LoomCompiler.compile(source, prelude: prelude.source.prepared.get(), libraries: registry ?? prelude.libraries,
                                        resources: LoomSVG.fileResolver(base: folder), modules: LoomScreenBuild.moduleFiles(root: root), sourceID: file.path)
    }

    convenience init(_ options: Options, state extra: [String: Value] = [:], fixture: Fixture? = nil) throws {
        guard let screenURL = options.screen else { throw Failure(Options.usage) }
        let prelude = try Prelude.cached(options.prelude)
        let scenario = try fixture?.scenario ?? Scenario(options.mock, name: options.scenario)
        let theme = try Self.palette(options, mockTheme: scenario.theme)
        let images = try Images(icons: options.icons, media: options.media)
        let environment = try Environment(options.strings)
        for (key, value) in scenario.strings { environment.strings[key] = value.text }
        var document = try fixture?.document ?? Self.load(options, prelude: prelude), registry = fixture?.registry ?? prelude.libraries
        #if LOOM_PORTABLE
        if fixture == nil, let folder = options.overrides {
            let served = UserScreens.serve(screenURL.deletingPathExtension().lastPathComponent, bundled: document, from: screenURL, prelude: prelude, in: folder)
            (document, registry) = (served.document, served.libraries)
        }
        #endif
        images.prepare(document.constantImageNames)
        let clock = Clock(), mock = LoomMockSession(recordCalls: false)
        mock.delivery = { clock.schedule($0 / 1000, $1) }
        mock.missing = { Log.note("mock call: \($0)") }
        registry = clock.install(in: registry, for: document)
        var parts = Parts(document: document, title: options.title ?? (document.title.isEmpty ? screenURL.deletingPathExtension().lastPathComponent : document.title),
                          size: options.size ?? Self.size(scenario, document, isFixture: options.isFixture), theme: theme, images: images, environment: environment,
                          libraries: fixture == nil ? mock.libraries(registry, document: document, responses: scenario.libraries) : registry, clock: clock)
        parts.state = scenario.state.merging(extra) { $1 }
        parts.updates = options.isFixture ? [:] : scenario.update
        (parts.rightToLeft, parts.background) = (scenario.rightToLeft, options.background)
        parts.chosenTheme = { try Self.palette(options, mockTheme: scenario.theme) }
        (parts.nativeControls, parts.isFixture, parts.probe) = (prelude.nativeControls, options.isFixture, fixture?.probe)
        parts.models = options.models
        #if LOOM_PORTABLE
        parts.sounds = options.sounds
        #endif
        parts.origin = try ScreenOrigin(options, scenario, mock)
        self.init(parts)
    }

    private static func size(_ scenario: Scenario, _ document: Document, isFixture: Bool) -> CGSize {
        func side(_ name: String, _ chosen: Double?, _ usual: Double) -> Double {
            chosen ?? (isFixture ? document.meta[name]?.asDouble.flatMap { (1...2048).contains($0) ? $0 : nil } : nil) ?? usual
        }
        return CGSize(width: side("width", scenario.width, isFixture ? 400 : 420), height: side("height", scenario.height, 700))
    }

    private static func palette(_ options: Options, mockTheme: String?) throws -> Palette {
        if SystemTheme.isDark, let dark = try? Palette(file: options.theme, name: options.resolvedTheme(mockTheme: mockTheme, systemIsDark: true)) { return dark }
        return try Palette(file: options.theme, name: options.resolvedTheme(mockTheme: mockTheme))
    }
}

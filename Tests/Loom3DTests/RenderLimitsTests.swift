import AppKit
import Metal
import simd
import XCTest
@testable import Loom3D
@testable import LoomUI
import LoomCompiler
import LoomCore
import LoomModelPayload

final class RenderLimitsTests: Loom3DTestCase {
    static let artifacts = ProcessInfo.processInfo.environment["LOOM_RENDER_ARTIFACTS"].map { URL(fileURLWithPath: $0) }

    override func setUp() {
        super.setUp()
        var payload = ModelPartTests.payload()
        payload.materials[0].name = "Hood.001"
        payload.materials[1].name = "Coat"
        if let decoded = try? ModelPreviewPayload.decode(payload.encoded(), limits: .standard) {
            ModelLibrary.register(name: "dog.glb", payload: decoded)
        }
    }

    static func scene(_ source: String) throws -> (view: LoomView, scene: Scene3DModel) {
        let view = try loomView(source, width: 240, height: 180)
        view.startSources()
        view.updateNow()
        let scene = try XCTUnwrap(view.plugin(LoomScenePlugin.self)).scene
        scene.rebuildBatches()
        return (view, scene)
    }

    static func dog(_ modifiers: String, material: String = "") -> String {
        """
        Scene3D(camera: .perspective(fov: 40, position: [0, 2.5, 7], target: [0, 0.6, 0]), background: "#000000", shadows: false) {
            Light(.ambient, intensity: 0.7)
            Light(.directional, intensity: 0.6, direction: [-0.3, -1, -0.5])
            Model("dog.glb"\(material))\(modifiers).id("dog")
        }.frame(width: 240, height: 180)
        """
    }

    func testMaterialColorsResolvePerGLTFMaterial() throws {
        let (_, scene) = try Self.scene(Self.dog(".color(\"#ff0000\").materialColors([\"HOOD\": \"#111111\", \"*\": [\"color\": \"#808080\", \"tint\": true, \"texture\": false]])"))
        let dog = try XCTUnwrap(scene.node("dog"))
        XCTAssertEqual(dog.materialTints.count, 2)
        XCTAssertEqual(dog.materialTints[0].color & 0x00FF_FFFF, 0x11_1111, "\"Hood.001\" matches \"hood\" exactly")
        XCTAssertEqual(dog.materialTints[0].flags, MaterialTint3D.overrides)
        XCTAssertEqual(dog.materialTints[0].packed(material: 0xFFFF_FFFF, node: 0xFF00_00FF) & 0x00FF_FFFF, 0x11_1111, "an override is exact: the node tint stays off it")
        XCTAssertEqual(dog.materialTints[1].flags, MaterialTint3D.overrides | MaterialTint3D.dropsTexture | MaterialTint3D.keepsNodeTint, "\"*\" catches the rest")
        XCTAssertEqual(dog.materialTints[1].packed(material: 0xFFFF_FFFF, node: 0xFF00_00FF) & 0x00FF_FFFF, 0x00_0080, "tint: true multiplies the node colour in")

        let colors = try XCTUnwrap(MaterialColors3D(.record(LoomRecord(["body.*": .string("#010203"), "body.fur": .string("#040506"), "*": .string("#070809")]))))
        XCTAssertEqual(colors.tint(for: "body.fur").color & 0x00FF_FFFF, 0x06_0504)
        XCTAssertEqual(colors.tint(for: "body.tail").color & 0x00FF_FFFF, 0x03_0201)
        XCTAssertEqual(colors.tint(for: "eyes").color & 0x00FF_FFFF, 0x09_0807)
        XCTAssertNil(MaterialColors3D(.record(LoomRecord([:]))))
    }

    func testMaterialColorsRepaintOneMaterialInLitAndGlyphLooks() throws {
        func count(_ frame: (pixels: [UInt8], width: Int, height: Int), _ test: (Int, Int, Int) -> Bool) -> Int {
            var n = 0
            for i in 0 ..< frame.width * frame.height {
                let b = Int(frame.pixels[i * 4]), g = Int(frame.pixels[i * 4 + 1]), r = Int(frame.pixels[i * 4 + 2])
                if test(r, g, b) { n += 1 }
            }
            return n
        }
        let red: (Int, Int, Int) -> Bool = { r, g, b in r > 70 && r > g * 2 && r > b * 2 }
        let green: (Int, Int, Int) -> Bool = { r, g, b in g > 60 && g > r + 25 && g > b + 25 }
        let size = CGSize(width: 240, height: 180)
        guard let plain = try Ascii3DTests.render(Self.dog(""), size: size),
              let black = try Ascii3DTests.render(Self.dog(".color(\"#ff8080\").materialColors([\"hood\": \"#111111\"])"), size: size),
              let glyphs = try Ascii3DTests.render(Self.dog(".materialColors([\"hood\": \"#2050ff\"])", material: ", material: .glyphs(\"#ffffff\", alphabet: \"#\", ink: 2)"), size: size) else {
            throw XCTSkip("Metal unavailable")
        }
        if let dir = Self.artifacts {
            Ascii3DTests.writePNG(plain.pixels, width: plain.width, height: plain.height, to: dir.appendingPathComponent("material-colors-plain.png"))
            Ascii3DTests.writePNG(black.pixels, width: black.width, height: black.height, to: dir.appendingPathComponent("material-colors-black-hood.png"))
            Ascii3DTests.writePNG(glyphs.pixels, width: glyphs.width, height: glyphs.height, to: dir.appendingPathComponent("material-colors-glyphs.png"))
        }
        let redBefore = count((plain.pixels, plain.width, plain.height), red)
        XCTAssertGreaterThan(redBefore, 2000, "the hood material draws red")
        XCTAssertLessThan(count((black.pixels, black.width, black.height), red), redBefore / 50, "the hood turns black even under a red node tint")
        XCTAssertGreaterThan(count((black.pixels, black.width, black.height), { r, g, b in r + g + b > 90 }), 1000, "the coat still draws lit")
        XCTAssertGreaterThan(count((glyphs.pixels, glyphs.width, glyphs.height), { r, g, b in b > 120 && b > r + 60 }), 300, "the glyph look strokes the hood in its own colour")
        XCTAssertLessThan(count((glyphs.pixels, glyphs.width, glyphs.height), red), redBefore / 50)
        XCTAssertGreaterThan(count((plain.pixels, plain.width, plain.height), green), 500)
    }

    func testGlyphScalarHelpers() {
        XCTAssertNil(LoomGlyphScalars.rejection("₿"))
        XCTAssertNotNil(LoomGlyphScalars.rejection("   "))
        XCTAssertEqual(LoomGlyphScalars.extended(in: "a₿b€₿"), [0x20BF, 0x20AC])
    }

    func testScenesGiveUnicodeGlyphsStableBoundedCodes() throws {
        let (_, scene) = try Self.scene("""
        Scene3D(background: "#000") {
            Particles3D(count: 20, glyphs: "₿*$", collide: true, splash: "°.").id("coins")
            Mesh(.box).material(.glyphs("#fff", alphabet: "█▓₿")).id("wall")
            GlyphGrass(area: [2, 2], glyphs: "↑/").id("grass")
        }.frame(width: 200, height: 100)
        """)
        XCTAssertEqual(scene.glyphCodes.scalars, [0x20BF, 0xB0, 0x2588, 0x2593, 0x2191])
        let coins = try XCTUnwrap(scene.node("coins")?.particles)
        XCTAssertEqual(coins.glyphs, [128, UInt8(ascii: "*"), UInt8(ascii: "$")])
        XCTAssertEqual(coins.splashGlyphs, [129, UInt8(ascii: ".")])
        XCTAssertEqual(try XCTUnwrap(scene.node("wall")?.glyph).glyphs, [130, 131, 128], "the same glyph keeps its code across nodes")
        XCTAssertEqual(try XCTUnwrap(scene.node("grass")?.grass).cards.first.map { $0.glyph & 255 }.map { $0 == 132 || $0 == UInt32(UInt8(ascii: "/")) }, true)

        let codes = GlyphCodes3D()
        let many = (0 ..< 80).map { String(UnicodeScalar(0x2800 + $0)!) }.joined()
        for chunk in stride(from: 0, to: 80, by: 16) {
            let part = String(many.unicodeScalars.dropFirst(chunk).prefix(16).map(Character.init))
            _ = codes.codes(part)
        }
        XCTAssertEqual(codes.scalars.count, LoomGlyphScalars.maxPerScene, "a scene keeps at most 64 non-ASCII glyphs")
        XCTAssertEqual(codes.dropped, 16)
        XCTAssertEqual(codes.codes("⠀*"), [128, UInt8(ascii: "*")])
        XCTAssertEqual(GlyphCodes3D.ascii.codes("₿*"), [UInt8(ascii: "*")], "contexts without a scene stay ASCII")
        XCTAssertEqual(codes.codes(String(repeating: "😀", count: 10_000) + "*"), [], "scanning stops after 256 scalars")
    }

    func testExtendedAtlasHoldsOnlyTheRequestedGlyphsAndIsCached() throws {
        guard let device = MTLCreateSystemDefaultDevice(), let metal = Metal3D.shared() else { throw XCTSkip("Metal unavailable") }
        let atlas = try XCTUnwrap(GlyphAtlas3D(device: device, scalars: [0x20BF, 0x2588]))
        XCTAssertEqual(atlas.texture.arrayLength, 2 * GlyphAtlas3D.weights)
        XCTAssertLessThan(atlas.texture.allocatedSize, 100_000, "two glyphs in three weights cost tens of kilobytes")
        XCTAssertLessThanOrEqual(GlyphAtlas3D.bytes(glyphs: LoomGlyphScalars.maxPerScene), 700_000, "a full scene set stays under 0.7 MB")
        func coverage(_ slice: Int) -> Int {
            let w = GlyphAtlas3D.slot.x, h = GlyphAtlas3D.slot.y
            var pixels = [UInt8](repeating: 0, count: w * h)
            atlas.texture.getBytes(&pixels, bytesPerRow: w, bytesPerImage: w * h, from: MTLRegionMake2D(0, 0, w, h), mipmapLevel: 0, slice: slice)
            return pixels.filter { $0 > 128 }.count
        }
        XCTAssertGreaterThan(coverage(0), 150, "₿ has ink")
        XCTAssertGreaterThan(coverage(1), coverage(0), "a full block covers more than ₿")
        XCTAssertGreaterThan(coverage(2), coverage(0), "the bold ₿ is heavier")
        XCTAssertNil(GlyphAtlas3D(device: device, scalars: []))
        XCTAssertNil(metal.extraGlyphAtlas(Array(repeating: 0x2588, count: 65), wait: true), "more than 64 glyphs never builds")
        let first = try XCTUnwrap(metal.extraGlyphAtlas([0x2665, 0x2605], wait: true))
        XCTAssertTrue(first === metal.extraGlyphAtlas([0x2665, 0x2605], wait: false), "the same set comes from the cache")
        for k in 0 ..< 6 { _ = metal.extraGlyphAtlas([0x2190 + UInt32(k)], wait: true) }
        XCTAssertLessThanOrEqual(metal.cachedExtraAtlasBytes, Metal3D.extraAtlasCacheLimit * GlyphAtlas3D.bytes(glyphs: LoomGlyphScalars.maxPerScene) * 2)
        XCTAssertFalse(first === metal.extraGlyphAtlas([0x2665, 0x2605], wait: true), "the cache keeps four sets")
    }

    func testBitcoinParticlesAndBlockGlyphsDraw() throws {
        func source(_ glyphs: String, alphabet: String) -> String {
            """
            Scene3D(camera: .perspective(fov: 40, position: [0, 2.2, 6], target: [0, 1, 0]), background: "#000000", shadows: false) {
                Light(.ambient, intensity: 0.9)
                Mesh(.box).size([2, 2, 2]).position([-1.6, 1, 0]).material(.glyphs("#ffd040", alphabet: "\(alphabet)", scale: 4, ink: 3))
                Particles3D(count: 60, at: [1.6, 1.2, 0], area: [1.6, 1.6, 0.4], life: 30, size: 0.5, color: "#f7931a", glyphs: "\(glyphs)", lit: false)
            }.frame(width: 240, height: 180)
            """
        }
        let size = CGSize(width: 240, height: 180)
        guard let unicode = try Ascii3DTests.render(source("₿", alphabet: "█▓"), size: size, time: 0.5),
              let blank = try Ascii3DTests.render(source(".", alphabet: "."), size: size, time: 0.5) else { throw XCTSkip("Metal unavailable") }
        if let dir = Self.artifacts {
            Ascii3DTests.writePNG(unicode.pixels, width: unicode.width, height: unicode.height, to: dir.appendingPathComponent("unicode-glyphs.png"))
        }
        XCTAssertEqual(unicode.plugin.renderer?.glyphsPending, false, "a snapshot waits for the extra atlas")
        func lit(_ frame: (pixels: [UInt8], width: Int, height: Int, plugin: LoomScenePlugin, cpuMs: Double), right: Bool) -> Int {
            var n = 0
            for y in 0 ..< frame.height {
                for x in 0 ..< frame.width where (x > frame.width / 2) == right {
                    let i = (y * frame.width + x) * 4
                    if Int(frame.pixels[i]) + Int(frame.pixels[i + 1]) + Int(frame.pixels[i + 2]) > 200 { n += 1 }
                }
            }
            return n
        }
        XCTAssertGreaterThan(lit(unicode, right: true), lit(blank, right: true) * 3, "₿ particles carry far more ink than dots")
        XCTAssertGreaterThan(lit(unicode, right: false), lit(blank, right: false) * 3, "block glyphs fill the box faces")
        let bytes = Dictionary(uniqueKeysWithValues: unicode.plugin.renderer?.gpuBytes() ?? [])
        XCTAssertGreaterThan(bytes["glyphAtlasExtra"] ?? 0, 0)
        XCTAssertLessThan(bytes["glyphAtlasExtra"] ?? .max, 100_000, "three glyphs cost tens of kilobytes")
    }

    func testParticleSystemsAreCappedByPriorityAndShareOneBudget() throws {
        let systems = (0 ..< 70).map { "Particles3D(count: 100, at: [0, 1, \(-$0)], area: [1, 1, 1], life: 5).id(\"p\($0)\")" }.joined(separator: "\n")
        let source = """
        Scene3D(camera: .perspective(fov: 50, position: [0, 2, 10], target: [0, 1, 0]), background: "#000", shadows: false) {
            Light(.ambient, intensity: 0.8)
            Particles3D(count: 50, follow: "camera", area: [10, 4, 10], life: 3).id("air")
            Particles3D(count: 100, at: [0, 1, 400], area: [1, 1, 1], life: 1).id("behind")
            \(systems)
        }.frame(width: 240, height: 180)
        """
        let (view, scene) = try Self.scene(source)
        XCTAssertEqual(scene.particleNodes.count, 72, "every system up to 256 stays a candidate")
        guard let plugin = view.plugin(LoomScenePlugin.self), let renderer = plugin.renderer else { throw XCTSkip("Metal unavailable") }
        let descriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm, width: 480, height: 360, mipmapped: false)
        descriptor.usage = [.renderTarget, .shaderRead]
        descriptor.storageMode = .shared
        guard let texture = renderer.metal.device.makeTexture(descriptor: descriptor) else { throw XCTSkip("Metal unavailable") }
        plugin.render(dt: 0, snapshot: texture)
        let drawn = renderer.particleDraws.map { $0.node.id }
        XCTAssertEqual(drawn.count, ParticlesSpec3D.maxSystems)
        XCTAssertEqual(drawn.first, "air", "a camera-following system goes first")
        XCTAssertFalse(drawn.contains("behind"), "a system behind the camera is skipped")
        XCTAssertEqual(Array(drawn.dropFirst().prefix(3)), ["p0", "p1", "p2"], "then the nearest")
        XCTAssertFalse(drawn.contains("p69"), "the farthest are left out")
        let ranks = renderer.particleDraws.map(\.rank)
        XCTAssertEqual(ranks, ranks.sorted())
        XCTAssertGreaterThan(renderer.stats.drawCalls, ParticlesSpec3D.maxSystems - 1)
        XCTAssertEqual(ParticlesSpec3D.budget(.untrusted), 3000, "48 systems still share one 3000-particle budget")
    }

    func testPluginEngine190FeaturesAreDetected() throws {
        func feature(_ body: String) throws -> String? {
            LoomScenePlugin.pluginEngine190Feature(try LoomCompiler.compile("Scene3D(background: \"#000\") { \(body) }.frame(height: 100)"))
        }
        XCTAssertNil(try feature("Particles3D(count: 20, glyphs: \"*\") Mesh(.box).material(.glyphs(\"#fff\", alphabet: \"#=\")) Model(\"dog.glb\").color(\"#f00\")"))
        XCTAssertEqual(try feature("Model(\"dog.glb\").materialColors([\"hood\": \"#111111\"])"), "Model .materialColors")
        XCTAssertNotNil(try feature("Particles3D(count: 20, glyphs: \"₿\")"))
        XCTAssertNotNil(try feature("Particles3D(count: 20, glyphs: \"*\", collide: true, splash: [\"glyphs\": \"°\"])"))
        XCTAssertNotNil(try feature("GlyphGrass(area: [2, 2], glyphs: \"↑\")"))
        XCTAssertNotNil(try feature("Mesh(.box).material(.glyphs(\"#fff\", alphabet: \"█\"))"))
        XCTAssertNotNil(try feature("Mesh(.box).material(.glyphs(\"#fff\", alphabets: [\"hood\": [\"alphabet\": \"♥\"]]))"))
        let doc = try LoomCompiler.compile("""
        state hood = "#111111"
        Scene3D(background: "#000") {
            Model("dog.glb").materialColors(["hood": hood])
        }.frame(height: 100)
        """)
        XCTAssertEqual(LoomScenePlugin.pluginEngine190Feature(doc), "Model .materialColors")
        let dynamic = try LoomCompiler.compile("""
        state suffix = "$"
        state n = 20
        Scene3D(background: "#000") {
            Particles3D(count: n, glyphs: "₿" + suffix)
        }.frame(height: 100)
        """)
        XCTAssertNotNil(LoomScenePlugin.pluginEngine190Feature(dynamic), "a glyph string pushed into a 3D node counts")
        let sixteen = (0 ..< 16).map { _ in "Particles3D(count: 10)" }.joined(separator: " ")
        XCTAssertNil(try feature(sixteen))
        XCTAssertEqual(try feature(sixteen + " Particles3D(count: 10)"), "more than 16 Particles3D systems in one document")
    }
}

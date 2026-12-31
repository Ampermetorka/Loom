import Foundation
import LoomAudio
import XCTest
@testable import LoomDesktop
@testable import LoomRenderer

final class OptionsTests: XCTestCase {
    func testDarkMockDoesNotOverrideAnExplicitThemeName() throws {
        XCTAssertEqual(try Options(["screen.loom"]).resolvedTheme(mockTheme: "dark"), "Night")
        XCTAssertEqual(try Options(["screen.loom"]).resolvedTheme(mockTheme: nil), "Day")
        XCTAssertEqual(try Options(["screen.loom", "--theme", "Day"]).resolvedTheme(mockTheme: "dark"), "Day")
        XCTAssertEqual(try Options(["screen.loom", "--theme", "themes.json:Custom"]).resolvedTheme(mockTheme: "dark"), "Custom")
        XCTAssertEqual(try Options(["screen.loom", "--theme", "themes.json"]).resolvedTheme(mockTheme: "dark"), "Night")
    }

    func testThemeFilesKeepTheirOriginalCase() throws {
        let file = try Options(["screen.loom", "--theme", "Palette.JSON"])
        XCTAssertEqual(file.theme?.lastPathComponent, "Palette.JSON")
        XCTAssertEqual(file.resolvedTheme(mockTheme: "dark"), "Night")

        let named = try Options(["screen.loom", "--theme", "My Palette.JsOn:Custom"])
        XCTAssertEqual(named.theme?.lastPathComponent, "My Palette.JsOn")
        XCTAssertEqual(named.resolvedTheme(mockTheme: "dark"), "Custom")
    }

    func testThemeOptionUsedAsInputTextKeepsTheFixtureTheme() throws {
        let folder = try temporaryFolder()
        let screen = folder.appendingPathComponent("fixture.loom").path
        try Data(#"{"fixture":{"theme":"Night"}}"#.utf8).write(to: folder.appendingPathComponent("desktop.json"))

        for option in ["--type", "--commit", "--preedit"] {
            let options = try Options([screen, option, "--theme"])
            XCTAssertEqual(options.resolvedTheme(mockTheme: nil), "Night", option)
        }
        XCTAssertEqual(try Options([screen, "--type", "--theme", "--theme", "Day"]).resolvedTheme(mockTheme: nil), "Day")
        XCTAssertEqual(try Options([screen, "--theme", "themes.json"]).resolvedTheme(mockTheme: nil), "Day")
    }

    func testCustomMockDoesNotInheritFixtureScenario() throws {
        let folder = try temporaryFolder()
        let screen = folder.appendingPathComponent("fixture.loom").path
        let customMock = folder.appendingPathComponent("custom.json").path
        try Data(#"{"fixture":{"mock":"bundled.json","scenario":"user"}}"#.utf8)
            .write(to: folder.appendingPathComponent("desktop.json"))
        try Data("{}".utf8).write(to: folder.appendingPathComponent("fixture.mock.json"))

        let defaults = try Options([screen])
        XCTAssertEqual(defaults.mock?.lastPathComponent, "bundled.json")
        XCTAssertEqual(defaults.scenario, "user")

        let adjacent = try Options([screen, "--scenario", "member"])
        XCTAssertEqual(adjacent.mock?.lastPathComponent, "fixture.mock.json")
        XCTAssertEqual(adjacent.scenario, "member")

        let custom = try Options([screen, "--mock", customMock])
        XCTAssertEqual(custom.mock?.lastPathComponent, "custom.json")
        XCTAssertNil(custom.scenario)

        let customScenario = try Options([screen, "--mock", customMock, "--scenario", "preview"])
        XCTAssertEqual(customScenario.mock?.lastPathComponent, "custom.json")
        XCTAssertEqual(customScenario.scenario, "preview")
    }

    func testPreeditKeepsAtSignsInMarkedText() throws {
        let cases: [(argument: String, text: String, start: UInt32, end: UInt32)] = [
            ("@", "@", .max, .max),
            ("name@example.com", "name@example.com", .max, .max),
            ("name@1,missing,2", "name@1,missing,2", .max, .max),
            ("name@example.com@5,8", "name@example.com", 5, 8),
            ("@0,0", "", 0, 0),
        ]
        for sample in cases {
            let options = try Options(["demo.loom", "--preedit", sample.argument])
            guard case let .preedit(text, start, end)? = options.steps.first else {
                XCTFail("Missing preedit step for \(sample.argument)")
                continue
            }
            XCTAssertEqual(text, sample.text, sample.argument)
            XCTAssertEqual(start, sample.start, sample.argument)
            XCTAssertEqual(end, sample.end, sample.argument)
        }
    }

    func testSoundsOptionOpensAndPlaysThroughHostSoundFiles() throws {
        let folder = try temporaryFolder()
        let sounds = folder.appendingPathComponent("sounds")
        try FileManager.default.createDirectory(at: sounds, withIntermediateDirectories: true)
        let samples = [Int16](repeating: 8192, count: 1600)
        func bytes(_ values: [Int], _ width: Int) -> Data { Data(values.flatMap { value in (0..<width).map { UInt8(truncatingIfNeeded: value >> ($0 * 8)) } }) }
        let wave: [Data] = [Data("RIFF".utf8), bytes([samples.count * 2 + 36], 4), Data("WAVEfmt ".utf8),
                            bytes([16], 4), bytes([1, 1], 2), bytes([8000, 16000], 4), bytes([2, 16], 2),
                            Data("data".utf8), bytes([samples.count * 2], 4), bytes(samples.map(Int.init), 2)]
        try Data(wave.joined()).write(to: sounds.appendingPathComponent("a.wav"))
        try Data(#"{"ding":"a.wav"}"#.utf8).write(to: sounds.appendingPathComponent("sounds.json"))
        let page = folder.appendingPathComponent("screen.loom")
        try Data("import audio\nRect().frame(width: 100, height: 100).onTap { audio.play(\"ding\") }".utf8).write(to: page)
        let options = try Options([page.path])
        XCTAssertNotNil(options.sounds)
        XCTAssertThrowsError(try Options([page.path, "--sounds", folder.appendingPathComponent("absent.json").path]))
        LoomAudio.install()
        let screen = try Screen(options)
        Desktop.screen = screen
        defer { Desktop.screen = nil }
        screen.clock.uptime = { 0 }
        let size = CGSize(width: 100, height: 100)
        screen.frame(size, scale: 1, time: 0)
        screen.click(CGPoint(x: 50, y: 50))
        screen.frame(size, scale: 1, time: 0.1)
        XCTAssertGreaterThan(loudest(within: 0.5), 0.2)
    }
}

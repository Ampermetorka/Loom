@testable import LoomDesktop
@testable import LoomRenderer
import CLoomHost
import LoomCompiler
@testable import LoomCore
import XCTest

extension RustHostedPage {
    func tabLens(at time: Double) -> (frame: CGRect, size: CGSize, optics: Double, lift: Double, moves: Bool)? {
        guard var lens = observe([.string("tabLens"), .double(time)]), let frame = lens.rect(), let size = lens.size(),
              let optics = lens.double(), let lift = lens.double(), let moves = lens.byte() else { return nil }
        return (frame, size, optics, lift, moves == 1)
    }

    var hasLens: Bool { observe([.string("tabLens"), .double(0)])?.isAtEnd == false }
}

final class TabLensTests: XCTestCase {
    private let size = CGSize(width: 440, height: 100)
    private var time = 0.0

    private static let bar = """
    meta tabGroup = "tabs"
    meta tabGroupState = "group"
    state tabs = ["a", "b", "c", "d"]
    state group = ["selected": 1, "reorder": false, "hidden": false]
    state log = ""
    on tabSelect(index, dragged) {
        log = log + "s" + str(index) + (dragged ? "d" : "") + ";"
        group = [...group, "selected": index]
    }
    on tabRepeat(index) { log = log + "r" + str(index) + ";" }
    on tabReorder(from, to) { log = log + "m" + str(from) + str(to) + ";" }
    ZStack(alignment: .topLeading) {
        Rect().fill("#ffffff").frame(width: 440, height: 100)
        ZStack(alignment: .topLeading) {
            ZStack(alignment: .topLeading) {
                for i in range(count(tabs)) key tabs[i] {
                    ZStack(alignment: .topLeading) {
                        ZStack { Rect().fill("#00c000").frame(width: 24, height: 24) }.frame(width: 24, height: 24).margin(leading: 37, top: 8).id("tabs.icon." + tabs[i])
                    }.frame(width: 98, height: 40).margin(leading: 4 + i * 98, top: 4).id("tabs.item." + tabs[i])
                }
            }.id("tabs.items").frame(width: 400, height: 48)
        }.id("tabs").frame(width: 400, height: 48).glass(radius: 24).margin(leading: 20, top: 26)
    }.fillWidth().fillHeight()
    """
    private static let plain = bar.replacingOccurrences(of: ".glass(radius: 24)", with: "")
    private static let inks = "meta tabGroupInk = \"text\"\nmeta tabGroupSelectedInk = \"accent\"\n"
    private static let elastic = "meta tabGroupElasticSelection = true\n"
    private static let elasticBar = inks + elastic + bar
    private static let rowless = elasticBar.replacingOccurrences(of: ".id(\"tabs.items\")", with: "")
    private static let fading = elasticBar.replacingOccurrences(of: ".id(\"tabs.item.\" + tabs[i])", with: ".id(\"tabs.item.\" + tabs[i]).transition(\"|fade/500/linear\")")
    static let leaving = fading.replacingOccurrences(of: "\"selected\": index]", with: "\"selected\": index]\n        tabs = [\"b\", \"c\", \"d\"]")
    private static let three = fading.replacingOccurrences(of: ", \"d\"]", with: "]")
    private static let leavingLast = three.replacingOccurrences(of: "\"selected\": index]", with: "\"selected\": 1]\n        tabs = [\"a\", \"b\"]")
    private static let pickedLast = three.replacingOccurrences(of: "\"reorder\": false", with: "\"reorder\": true")
        .replacingOccurrences(of: "str(to) + \";\" }", with: "str(to) + \";\"\n        tabs = [\"a\", \"c\"] }")
    static let departures = [leaving, leavingLast, pickedLast]
    static let comparisonBars = [bar, elasticBar, rowless, fading] + departures

    override func setUpWithError() throws {
        prepareDesktopText()
        keepGlass()
        GlassClock.override = nil
        hold(TabGroup.lensEnabled, { true }) { TabGroup.lensEnabled = $0 }
        (GlassSetting.requested, GlassSetting.supported, GlassSetting.systemReducesTransparency) = (.gpui, { true }, false)
    }

    private func group(_ selected: Int, reorder: Bool = false, hidden: Bool = false) -> Value { .record(["selected": .int(selected), "reorder": .bool(reorder), "hidden": .bool(hidden)]) }

    private func open(_ source: String = bar, _ state: Value? = nil, rightToLeft: Bool = false) throws -> Screen {
        GlassClock.override = { [unowned self] in time }
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: state.map { ["group": $0] } ?? [:], rightToLeft: rightToLeft)
        screen.clock.uptime = { 0 }
        screen.frame(size, scale: 2, time: time)
        return screen
    }

    private func item(_ index: Int, _ shift: Int = 0) -> CGPoint { CGPoint(x: 20 + 4 + 98 * index + 49 + shift, y: 50) }
    private func frame(_ screen: Screen, after pause: Double) { time += pause; screen.frame(size, scale: 2, time: time) }
    private func press(_ screen: Screen, _ p: CGPoint) { screen.down(p, button: 0, clicks: 1, modifiers: 0) }

    func testTheLensNeedsTheWishOfTheAppAndGlassThatWorks() throws {
        let cases: [(name: String, wish: Bool, wanted: GlassBackend, supported: Bool, reduced: Bool)] = [
            ("all agree", true, .gpui, true, false), ("the app does not want it", false, .gpui, true, false), ("the person switched glass off", true, .flat, true, false),
            ("the renderer has no glass", true, .gpui, false, false), ("the system reduces transparency", true, .gpui, true, true),
        ]
        for (name, wish, wanted, supported, reduced) in cases {
            TabGroup.lensEnabled = { wish }
            (GlassSetting.requested, GlassSetting.supported, GlassSetting.systemReducesTransparency) = (wanted, { supported }, reduced)
            let screen = try open()
            press(screen, item(1))
            XCTAssertEqual(screen.hostedPage?.hasLens, name == "all agree", name)
            XCTAssertEqual(screen.hostedPage?.tabLens(at: 0) != nil, name == "all agree", name)
        }
    }

    func testABarThatIsHiddenOrGoneLetsTheIconsOfItsTabsGo() throws {
        let source = Self.inks + Self.bar.replacingOccurrences(of: "state log = \"\"", with: "state log = \"\"\nstate gone = false").replacingOccurrences(of: ".id(\"tabs\")", with: ".id(gone ? \"\" : \"tabs\")")
        for (name, value) in [("group", group(1, hidden: true)), ("gone", .bool(true))] {
            let screen = try open(source)
            weak var icon: Element?
            icon = screen.element(withId: "tabs.icon.a")
            XCTAssertNotNil(icon, name)
            screen.runtime.set(name, value)
            screen.runtime.set("tabs", .list([]))
            frame(screen, after: 1)
            XCTAssertNil(icon, name)
        }
    }

    private func shot(_ source: String, dark: Bool = false, _ steps: [Options.Step] = []) throws -> TestPNG.Picture {
        try XCTSkipUnless(loom_glass_supported())
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: [:])
        if dark { screen.wear(try Palette(file: nil, name: "Night")) }
        return try XCTUnwrap(TestPNG.decode(pictureData(screen, ["--scale", "2"], steps: steps)))
    }

    private func settled(_ step: Options.Step) -> [Options.Step] { [step] + (0 ..< 180).map { _ in .wait(1.0 / 60) } }
    private func pressing(_ index: Int) -> [Options.Step] { settled(.mouse(1, item(index).x, 50)) }
    private func width(_ picture: TestPNG.Picture, around x: Double, _ belongs: ((r: Int, g: Int, b: Int)) -> Bool) -> Int {
        (Int(x * 2) - 60 ..< Int(x * 2) + 60).filter { belongs(picture.rgb($0, 100)) }.count
    }
    private func isGreen(_ p: (r: Int, g: Int, b: Int)) -> Bool { p.g > 150 && p.r < 90 && p.b < 90 }
    private func height(_ picture: TestPNG.Picture, at x: Double, _ belongs: ((r: Int, g: Int, b: Int)) -> Bool) -> Int {
        (0 ..< 200).filter { belongs(picture.rgb(Int(x * 2), $0)) }.count
    }

    func testWithoutTheLensTheBarLooksAsWithoutGlass() throws {
        let steps: [[Options.Step]] = [[], pressing(1), pressing(1) + settled(.mouse(3, 200, 50))]
        for dark in [false, true] {
            for (index, steps) in steps.enumerated() {
                TabGroup.lensEnabled = { false }
                let flat = try shot(Self.plain, dark: dark, steps)
                GlassSetting.requested = .flat
                XCTAssertEqual(flat.rgba, try shot(Self.plain, dark: dark, steps).rgba)
                TabGroup.lensEnabled = { true }
                XCTAssertEqual(flat.rgba, try shot(Self.plain, dark: dark, steps).rgba, "a person without glass never sees the lens")
                GlassSetting.requested = .gpui
                XCTAssertEqual(flat.rgba == (try shot(Self.plain, dark: dark, steps).rgba), index == 0, "a resting lens in a bar without glass is the flat marker")
            }
        }
    }

    func testAGlassBarMarksTheSelectedTabAtRest() throws {
        for dark in [false, true] {
            let rest = try shot(Self.bar, dark: dark), marked = rest.rgb(Int(2 * item(1, -35).x), 100), beside = rest.rgb(Int(2 * item(2, -35).x), 100)
            XCTAssertLessThan(marked.g, beside.g - 8, dark ? "dark" : "light")
        }
    }

    func testTheLensOfABarThatStretchesStaysGlass() throws {
        let source = Self.elastic + Self.bar, held = try shot(source, pressing(1)), dragged = try shot(source, pressing(1) + settled(.mouse(3, item(1, 4).x, 50)))
        XCTAssertGreaterThan(width(held, around: item(1).x, isGreen), 54)
        XCTAssertEqual(Double(width(dragged, around: item(1).x, isGreen)), Double(width(held, around: item(1).x, isGreen)), accuracy: 3)
    }

    func testTheLensEnlargesTheIconBelowItAndKeepsItsColors() throws {
        for source in [Self.bar, Self.plain] {
            let rest = try shot(source), pressed = try shot(source, pressing(1))
            XCTAssertEqual(width(rest, around: item(1).x, isGreen), 48)
            XCTAssertEqual(Double(width(pressed, around: item(1).x, isGreen)), 48 * 1.16, accuracy: 3)
            XCTAssertEqual(width(pressed, around: item(2).x, isGreen), 48, "only the tab under the lens grows")
        }
    }

    func testALiftedLensBendsWhatLiesBelowItAndHasAnOutlineAndAColoredRim() throws {
        let page = "Rect().fill(\"#ffffff\").frame(width: 440, height: 100)", stripe = "\nRect().fill(\"#000000\").frame(width: 6, height: 100).margin(leading: 220)"
        let source = Self.plain.replacingOccurrences(of: page, with: page + stripe).replacingOccurrences(of: "\"reorder\": false", with: "\"reorder\": true").replacingOccurrences(of: "#00c000", with: "#00c00080")
        let left = Int(2 * item(1, -57).x), right = Int(2 * item(1, 57).x)
        for (name, steps) in [("the selected tab", pressing(1)), ("a picked tab", pressing(0) + settled(.mouse(3, item(1).x, 50)))] {
            let lens = try shot(source, steps), rim = lens.rgb(left + 1, 96)
            XCTAssertLessThan(lens.rgb(right, 100).g, 200, "\(name): the outline")
            XCTAssertGreaterThan(lens.rgb(right - 8, 100).g, 200, "\(name): the stripe moves away from the end of the lens")
            XCTAssertGreaterThan(rim.r, rim.b + 30, "\(name): the rim")
            XCTAssertEqual(Double(lens.rgb(Int(2 * item(1).x), 100).r), 127, accuracy: 10, "\(name): an icon that lets light through is drawn once")
        }
    }

    func testTabsThatStandInTheGroupItselfLieAboveTheLens() throws {
        let source = Self.bar.replacingOccurrences(of: ".id(\"tabs.items\")", with: ""), rest = try shot(source), pressed = try shot(source, pressing(1))
        for picture in [rest, pressed] { XCTAssertEqual(width(picture, around: item(1).x, isGreen), 48) }
        let above = Int(2 * item(1).x) + (48 * pressed.width)
        XCTAssertNotEqual(Array(pressed.rgba[4 * above ..< 4 * above + 3]), Array(rest.rgba[4 * above ..< 4 * above + 3]), "the lens reaches over the bar")
    }

    func testInABarThatFadesTheMarkerIsFlat() throws {
        let source = Self.plain.replacingOccurrences(of: ".id(\"tabs\")", with: ".id(\"tabs\").opacity(0.5)").replacingOccurrences(of: "\"reorder\": false", with: "\"reorder\": true")
        for (name, steps) in [("the selected tab", pressing(1)), ("a picked tab", pressing(0) + settled(.mouse(3, item(1).x, 50)))] {
            let marked = try shot(source, steps)
            for (x, y) in [(item(1, 30).x, 30.0), (item(1, -30).x, 50), (item(1, 30).x, 70)] {
                let p = marked.rgb(Int(2 * x), Int(2 * y))
                XCTAssertEqual(Double(p.r), 255 * (1 - 0.08 * 0.5), accuracy: 2, name)
                XCTAssertEqual([p.g, p.b], [p.r, p.r], name)
            }
        }
    }

    func testCopiesOfABarAreDrawnUnderTheLensToo() throws {
        let row = ".id(\"tabs.items\")", size = ".frame(width: 400, height: 48)"
        for (name, source, element) in [("a bar", Self.plain, ".id(\"tabs\")"), ("a bar without a row", Self.plain.replacingOccurrences(of: row, with: ""), ".id(\"tabs\")"), ("a row", Self.plain, row)] {
            for steps in element == row ? [[]] : [[], pressing(1)] {
                let picture = try shot(source.replacingOccurrences(of: element + size, with: element + size + ".replicate(count: 2, y: 40)"), steps)
                for y in [100, 180] { XCTAssertTrue(isGreen(picture.rgb(Int(2 * item(2).x), y)), "\(name) at \(y)") }
            }
        }
    }

    func testTheLensColorsTheIconsWithTheInksOfTheDocument() throws {
        let source = Self.inks + Self.bar
        for dark in [false, true] {
            let isBlue = { (p: (r: Int, g: Int, b: Int)) in p.b > 170 && p.b > p.r + 60 }
            let isNeutral = { (p: (r: Int, g: Int, b: Int)) in max(p.r, p.g, p.b) - min(p.r, p.g, p.b) < 12 && (dark ? p.g > 215 : p.g < 45) }
            let rest = try shot(source, dark: dark), pressed = try shot(source, dark: dark, pressing(1)), between = try shot(source, dark: dark, pressing(1) + settled(.mouse(3, item(1, 49).x, 50)))
            XCTAssertEqual(width(rest, around: item(1).x, isBlue), 48)
            XCTAssertEqual(width(rest, around: item(2).x, isNeutral), 48)
            XCTAssertEqual(Double(width(pressed, around: item(1).x, isBlue)), 48 * 1.16, accuracy: 3)
            XCTAssertEqual(width(pressed, around: item(2).x, isNeutral), 48)
            XCTAssertGreaterThan(width(between, around: item(1).x, isBlue), 10)
            XCTAssertGreaterThan(width(between, around: item(2).x, isBlue), 10)
            XCTAssertEqual(width(between, around: item(3).x, isNeutral), 48)
            let edge = Int(2 * (item(1, 49).x - 57)), middle = between.rgb(Int(2 * item(1, 8).x), 88)
            for x in edge + 6 ..< Int(2 * item(1, 8).x) {
                let p = between.rgb(x, 88)
                XCTAssertLessThan(max(abs(p.r - middle.r), abs(p.g - middle.g), abs(p.b - middle.b)), 12, "the icon beside the lens shines into it at \(x): \(p), \(middle)")
            }
        }
    }

    func testTheInkLiesWhereTheTabDrawsItsIcon() throws {
        let icon = "ZStack { Rect().fill(\"#00c000\").frame(width: 24, height: 24) }.frame(width: 24, height: 24).margin(leading: 37, top: 8)"
        let sources = [
            "a picture with padding": Self.bar.replacingOccurrences(of: icon, with: "Image(\"\").frame(width: 24, height: 24).padding(leading: 6, top: 4).margin(leading: 31, top: 4)"),
            "a tab with an offset": Self.bar.replacingOccurrences(of: ".id(\"tabs.item.\"", with: ".offset(y: 6).id(\"tabs.item.\""),
        ]
        for (name, source) in sources {
            XCTAssertNotEqual(source, Self.bar, name)
            let screen = try open(Self.inks + source), page = try XCTUnwrap(screen.hostedPage)
            let icons = ["a", "b", "c", "d"].compactMap { screen.element(withId: "tabs.icon." + $0) }
            XCTAssertEqual(icons.count, 4, name)
            for icon in icons {
                var frame = try XCTUnwrap(page.observe([.string("rect"), .string(icon.style.id), .bool(true)]))
                let drawn = screen.layer(icon).apply(.zero), inked = icon.layerFrame(in: try XCTUnwrap(frame.rect())).origin
                XCTAssertEqual(inked.x, drawn.x, accuracy: 0.01, name)
                XCTAssertEqual(inked.y, drawn.y, accuracy: 0.01, name)
            }
        }
    }

    func testTheInkSlidesWithItsTab() throws {
        let icon = "ZStack { Rect().fill(\"#00c000\")", mark = "Rect().fill(\"#ff00ff\").frame(width: 4, height: 24).margin(leading: 65, top: 8)\n"
        let source = Self.inks + Self.bar.replacingOccurrences(of: "on tabRepeat", with: "on drop() { withAnimation(20) { tabs = [\"b\", \"c\", \"d\"] } }\non tabRepeat").replacingOccurrences(of: icon, with: mark + icon)
        let end = { (picture: TestPNG.Picture) in
            (0 ..< 880).last {
                let p = picture.rgb($0, 100)
                return p.r > 200 && p.g < 90 && p.b > 200
            }
        }
        let picture = try shot(source, [.handle("drop", []), .wait(10)]), last = try XCTUnwrap(end(picture))
        XCTAssertGreaterThan(last, try XCTUnwrap(end(shot(source, [.handle("drop", []), .wait(30)]))) + 20, "the last tab is on its way")
        let ink = (last - 70 ..< last - 8).filter {
            let p = picture.rgb($0, 100)
            return max(p.r, p.g, p.b) < 60
        }
        XCTAssertEqual(Double(ink.count), 48, accuracy: 2, "the icon lies beside the mark of its tab")
    }

    func testTheColorOfTheSelectedTabHasTheShapeOfTheBentIcon() throws {
        let steps = pressing(1) + settled(.mouse(3, item(1, 49).x, 50)), icons = try shot(Self.bar, steps), colored = try shot(Self.inks + Self.bar, steps)
        var missed = 0
        for x in Int(2 * item(1, -8).x) + 10 ..< Int(2 * item(1, 106).x) - 10 {
            for y in 40 ..< 160 where isGreen(icons.rgb(x, y)) && colored.rgb(x, y).b < colored.rgb(x, y).r + 40 { missed += 1 }
        }
        XCTAssertLessThan(missed, 20)
    }

    func testTheLightUnderTheFingerInAnElasticBarFallsOnTheIconsBesideTheLens() throws {
        let calm = try shot(Self.inks + Self.bar, pressing(1)), lit = try shot(Self.elastic + Self.inks + Self.bar, pressing(1)), icon = Int(2 * item(2).x)
        XCTAssertGreaterThan(lit.rgb(icon, 100).g, calm.rgb(icon, 100).g + 8)
    }

    func testAPickedTabKeepsTheIconsInTheirOwnColors() throws {
        let source = Self.inks + Self.bar.replacingOccurrences(of: "\"reorder\": false", with: "\"reorder\": true")
        let picked = try shot(source, pressing(0) + settled(.mouse(3, item(0, 40).x, 50)))
        for tab in [item(0, 40), item(1), item(2)] { XCTAssertGreaterThan(width(picked, around: tab.x, isGreen), 40) }
        XCTAssertEqual(height(picked, at: item(0, 40).x, isGreen), 48, "the picked lens does not bend its own tab")
    }
}

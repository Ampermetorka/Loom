import Foundation
import LoomCompiler
@testable import LoomCore
@testable import LoomDesktop
@testable import LoomRenderer
@testable import LoomUI
import XCTest

final class SpokenRuleTests: XCTestCase {
    private struct Heard: Decodable, Equatable, CustomStringConvertible {
        var role: String
        var words: String
        var number: Double?
        var isOn: Bool?
        var help: String

        var description: String { "\(role) \"\(words)\" \(number.map { "\($0)" } ?? "-") \(isOn.map { $0 ? "on" : "off" } ?? "-") \"\(help)\"" }
    }

    private let series = "series: [[\"id\": \"a\", \"name\": \"Joined\", \"values\": [1, 2]], [\"id\": \"b\", \"name\": \"Left\", \"values\": [2, 1]]]"
    private var chart: String { "Chart(type: .bars, \(series), title: \"Members\")" }
    private let stack = "VStack { Text(\"One\"); Text(\"Two\") }"
    private let row = "HStack { Text(\"Wi-Fi\"); Text(\"Home network\") }.onTap { }"
    private let switchRow = "HStack { Text(\"Wi-Fi\"); Text(\"Home network\"); Toggle(value: true) }.onTap { }"

    private func views() -> [String] {
        let steps = "StepSlider(value: pick, steps: [[\"title\": \"1h\", \"label\": \"1 hour\"], [\"title\": \"1d\", \"label\": \"1 day\"]])"
        let marked = "Image(\"box\").checkmark(\"check\").selected(true)"
        let named = [".accessibilityLabel(\"Name\")", ".accessibility(\"Name\", value: \"given\")", ".accessibilityHelp(\"Help\")", ".disabled(true)"]
        let given = [".accessibilityValue(\"given\")", ".accessibilityValue(\"\")", ".accessibilityValue(\"0\")", ".accessibilityValue(3)", ".accessibilityValue(\"given ›\")", ".accessibilityValue(\" \")", ".accessibilityValue(false)", ".busy(on)"]
        let roles = ["button", "checkBox", "switch", "radioButton", "link", "image", "slider", "levelIndicator", "group", "row", "menuItem", "tabGroup", "staticText", "staticTextValue"]
        let groups: [(String, [String])] = [
            ("Text(\"Hello\")", named + given + roles.flatMap { [".accessibility(role: \"\($0)\")", ".accessibility(role: \"\($0)\", value: true)", ".accessibility(role: \"\($0)\", value: \"given\")"] }),
            ("Text(\"[Terms](terms)\").markdown()", []), ("Button(\"Go\") { }", named + given), ("Button { HStack { Text(\"One\"); Text(\"Two ›\") } }", named + given),
            ("Toggle(\"Wi-Fi\", isOn: $on)", named + given + [".accessibility(role: \"checkBox\")", ".accessibility(role: \"radioButton\")"]), ("Toggle(value: false)", named), (marked, named + given),
            ("Image(\"cat\").accessibilityLabel(\"Cat\")", given), ("Slider(value: $v)", named + given), ("Progress(0.25)", named + given), (steps, named + given), ("StepSlider(value: pick, steps: [])", []),
            (chart, named + given), ("ChartPreview(type: .line, \(series), range: [0.25, 0.75])", named + given), ("ChartLegend(\(series))", named + given),
            ("Segments(titles: [\"A\", \"B\"], selected: 1).accessibilityLabel(\"Tabs\")", [".disabled(true)", ".accessibilityHelp(\"Help\")"]),
            ("TextField(\"Name\", text: $name)", named), ("TextField(\"Name\", text: $name).secure()", named), ("SearchField(\"Name\", text: $name)", named),
            ("Rect()", [".accessibilityLabel(\"Dot\")", ".onTap { }", ".accessibilityAdjustable(increment: { v += 1 }, decrement: { v -= 1 }).accessibility(\"Zoom\", value: \"50%\")"]),
            (row, named + given + roles.map { ".accessibility(role: \"\($0)\")" }), (switchRow, named + given + roles.map { ".accessibility(role: \"\($0)\")" }),
            (stack, roles.flatMap { [".accessibility(role: \"\($0)\")", ".accessibility(\"Box\", role: \"\($0)\", value: \"given\")"] } + roles.filter { $0 != "tabGroup" }.map { ".accessibility(role: \"\($0)\", value: \"given\", selected: false)" } + [".accessibility(\"Box\", role: \"groupWithChildren\")", ".accessibility(\"Box\", role: \"buttonWithChildren\", value: \"given\")"]),
            ("HStack { Text(\"Wi-Fi\"); Text(\"On\"); Text(\"›\") }.onTap { }", given), ("HStack { Toggle(value: false) }.onTap { }", named + given), ("HStack { Text(\"Red\"); \(marked) }.onTap { }", named + given),
            ("HStack { Text(\"Open\"); Text(\"now\").accessibilityHelp(\"Opens it\") }.onTap { }", [".accessibilityHelp(\"Help\")"]),
            ("HStack { Text(\"Code\"); Text(\"1234\").accessibility(role: \"sensitive\") }.onTap { }", []),
        ]
        let unnamedTabs = [stack, row, switchRow].map { $0 + ".accessibility(role: \"tabGroup\")" }
        return groups.flatMap { view, endings in ([""] + endings).map { view + $0 } }.filter { !(["Rect()", stack] + unnamedTabs).contains($0) }
    }

    private func document(_ view: String) throws -> Document {
        try LoomCompiler.compile("state on = true\nstate v = 0.5\nstate pick = 1\nstate name = \"Ann\"\nVStack { \(view).id(\"view\") }")
    }

    private func joined(_ label: String, _ value: String) -> String { label == value ? label : [label, value].filter { !$0.isEmpty }.joined(separator: ", ") }

    private func desktop(_ document: Document) throws -> Heard {
        let size = CGSize(width: 400, height: 400), screen = try Screen(document: document, title: "", size: size, state: [:], rightToLeft: false)
        screen.frame(size, scale: 1, time: 0)
        let kind = try XCTUnwrap(screen.element(withId: "view")).kind
        let node = try XCTUnwrap(screen.accessNodes().first { elementID($0) == "view" && (kind != .segments || $0.role == .radioGroup) })
        let roles: [Access.Role: LoomAccessibilityRole] = [.toggle: .checkBox, .text: .staticText, .meter: .levelIndicator, .progress: .progressIndicator, .field: .textField, .area: .textField, .search: .textField, .secret: .textField]
        let number = kind == .slider || kind == .progress ? node.range?.value : nil
        return Heard(role: roles[node.role].map { "\($0)" } ?? "\(node.role)", words: joined(node.label, node.value), number: node.value.isEmpty ? number : nil, isOn: node.on, help: node.help)
    }

    func testTheDesktopTellsWhatWasRecordedForEveryView() throws {
        let views = views(), file = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("SpokenRuleAnswers.json")
        let answers = try JSONDecoder().decode([Heard].self, from: Data(contentsOf: file))
        XCTAssertGreaterThan(views.count, 200)
        XCTAssertEqual(Set(views).count, views.count)
        XCTAssertEqual(answers.count, views.count)
        for (view, answer) in zip(views, answers) {
            let heard = try desktop(document(view))
            XCTAssertEqual(heard, answer, view)
            for (mark, typed) in [(".secure()", "Ann"), ("\"sensitive\"", "1234")] where view.contains(mark) {
                XCTAssertFalse("\(heard) \(answer)".contains(typed), view)
            }
        }
    }

    func testTheDesktopTellsWhatIsWrittenHere() throws {
        let steps = "StepSlider(value: 1, steps: [\"S\", \"M\"])", range = "S \u{2013} M", stars = "\u{2605}\u{2605}\u{2605}", details = "HStack { Text(\"Language\"); Text(\"English\") }.onTap { }"
        let empty = ".accessibilityValue(\"\")"
        let known: [(view: String, words: String, number: Double?, isOn: Bool?)] = [
            (steps, range + ", M", nil, nil), (steps + empty, range + ", M", nil, nil), (steps + ".accessibilityValue(\"medium\")", range + ", medium", nil, nil),
            (details, "Language, English", nil, nil), (details + empty, "Language, English", nil, nil), (details + ".accessibilityValue(\" \")", "Language", nil, nil),
            (details + ".accessibilityValue(\"German ›\")", "Language, German", nil, nil), (details + ".accessibilityLabel(\"App language\")", "App language", nil, nil),
            ("HStack { Text(\"Language\"); Text(\"English\"); Text(\"›\") }.onTap { }", "Language, English", nil, nil),
            (switchRow, "Wi-Fi, Home network", nil, true), (switchRow + empty, "Wi-Fi, Home network", nil, true), (switchRow + ".accessibilityValue(false)", "Wi-Fi, Home network", nil, false),
            (switchRow + ".accessibilityValue(\"Quiet\")", "Wi-Fi, Quiet", nil, true), (switchRow + ".accessibilityValue(\"0\")", "Wi-Fi, Home network", nil, false), (switchRow + ".accessibilitySelected(false)", "Wi-Fi, Home network", nil, true),
            (details + ".accessibility(role: \"radioButton\", value: \"0\")", "Language, English", nil, false), (details + ".accessibility(role: \"radioButton\", value: \"1\")", "Language, English", nil, true),
            (details + ".accessibility(role: \"checkBox\", value: \"rare\", selected: false)", "Language, rare", nil, false), (details + ".accessibilityValue(\"0\")", "Language, 0", nil, nil),
            ("Text(\"Emoji\").accessibility(role: \"radioButton\", value: \"0\")", "Emoji", nil, false), ("Text(\"Alerts\").accessibility(role: \"switch\", value: \"0\")", "Alerts", nil, false), ("Text(\"Cap\").accessibility(role: \"checkBox\", value: \"rare\", selected: false)", "Cap, rare", nil, false),
            ("Toggle(\"Wi-Fi\", isOn: $on)" + empty, "Wi-Fi", nil, true), ("Toggle(\"Wi-Fi\", isOn: $on).accessibilityValue(false)", "Wi-Fi", nil, true), ("Toggle(\"Wi-Fi\", isOn: $on).accessibilityValue(\"Quiet\")", "Wi-Fi, Quiet", nil, true),
            ("Slider(value: $v).accessibilityLabel(\"Volume\")" + empty, "Volume", 0.5, nil), ("Progress(0.25).accessibility(\"Upload\", value: \"a quarter\")", "Upload, a quarter", nil, nil),
            (chart, "Members, bars, 2 series", nil, nil), (chart + empty, "Members, bars, 2 series", nil, nil), (chart + ".accessibilityValue(\"rising\")", "Members, rising", nil, nil),
            ("ChartPreview(type: .line, \(series), range: [0.25, 0.75])" + empty, "Chart range, 25%\u{2013}75%", nil, nil), ("ChartLegend(\(series))" + empty, "Chart series, Joined, Left", nil, nil),
            ("Segments(titles: [\"A\", \"B\"], selected: 1).accessibilityLabel(\"Tabs\")", "Tabs, B", nil, nil),
            ("Text(\"\(stars)\").accessibility(role: \"staticTextValue\", value: 3)", "3", nil, nil), ("Text(\"\(stars)\").accessibility(role: \"staticTextValue\", value: \"\")", stars, nil, nil),
            ("Text(\"Hello\")" + empty, "Hello", nil, nil), ("Text(\"Hello\").accessibility(\"Unread\", value: \"5 messages\")", "Unread, 5 messages", nil, nil),
        ]
        for (view, words, number, isOn) in known {
            let heard = try desktop(document(view))
            XCTAssertEqual(heard, Heard(role: heard.role, words: words, number: number, isOn: isOn, help: ""), view)
        }
    }

    func testTheDesktopDiffersFromTheMacOnlyWhereAPlatformNeedsIt() throws {
        for view in ["Text(\"Hello\").onTap { }", "Image(\"cat\").onTap { }.accessibilityLabel(\"Cat\")"] {
            XCTAssertEqual(try desktop(document(view)).role, "button", view)
        }
        for role in ["tabGroup", "groupWithChildren", "buttonWithChildren"] {
            let words = try ["", ", value: \"given\""].map { try desktop(document(stack + ".accessibility(role: \"\(role)\"\($0))")).words }
            XCTAssertEqual(words, ["", "given"], role)
        }
        let size = CGSize(width: 400, height: 400), screen = try Screen(document: document(switchRow), title: "", size: size, state: [:], rightToLeft: false)
        screen.frame(size, scale: 1, time: 0)
        let node = try XCTUnwrap(screen.accessNodes().first)
        XCTAssertEqual([node.label, node.value], ["Wi-Fi", "Home network"])
    }
}

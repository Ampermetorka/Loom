import XCTest
import LoomCore
@testable import LoomUI

final class DocumentModalPlanTests: XCTestCase {
    private func plan(_ name: String, _ arguments: [Value]) -> LoomRecord {
        LoomDocumentModal.evaluate(name, arguments)
    }

    private func rect(_ values: [Double]) -> Value { .list(values.map(Value.double)) }

    private func style(_ fields: [String: Double]) -> Value { .record(fields.mapValues(Value.double)) }

    private func list(_ record: LoomRecord, _ field: String) -> [LoomRecord] {
        (record[field]?.asList ?? []).compactMap { if case let .record(entry) = $0 { return entry } else { return nil } }
    }

    func testResizeClampsAndSkipsAnimationWhileMorphing() {
        let open = plan("modalResize", [.double(340), .double(300), .bool(true), .bool(false)])
        XCTAssertEqual(open.frame("size"), CGRect(x: 0, y: 0, width: 340, height: 300))
        XCTAssertEqual(open["animate"], .bool(true))
        let morphing = plan("modalResize", [.double(-10), .double(0), .bool(true), .bool(true)])
        XCTAssertEqual(morphing.frame("size"), CGRect(x: 0, y: 0, width: 2, height: 2))
        XCTAssertEqual(morphing["animate"], .bool(false))
    }

    func testSheetMotionKeepsFullScreenFillsSeparateFromLiftedAndScaledSheets() {
        let lifted = plan("enterSheet", [.string("bottom"), .bool(false), .bool(true), .bool(false), .null, rect([20, 40, 300, 180]),
            style(["startAlpha": 0.1, "dismiss": 0.25, "lift": 100, "liftTime": 0.2])])
        let body = list(lifted, "body")
        XCTAssertEqual(body[0]["from"]?.asDouble, 0.1)
        XCTAssertEqual(body[1]["source"], rect([20, 140, 300, 180]))
        let background = plan("enterSheet", [.string("background"), .bool(true), .bool(false), .bool(true), .null, rect([0, 0, 500, 300]), style(["resize": 0.2])])
        XCTAssertTrue(list(background, "body").isEmpty)
        XCTAssertEqual(list(background, "backdrop")[0]["duration"]?.asDouble, 0.2)
        let fullScale = plan("enterSheet", [.string("scale"), .bool(true), .bool(true), .bool(false), .null, rect([0, 0, 500, 300]), style(["startAlpha": 0.1, "dismiss": 0.25])])
        XCTAssertEqual(list(fullScale, "body").count, 1)
        let scale = plan("enterSheet", [.string("scale"), .bool(false), .bool(true), .bool(false), .null, rect([0, 0, 500, 300]), style(["startAlpha": 0.1, "startScale": 0.6, "spring": 0.35])])
        XCTAssertEqual(list(scale, "body")[1]["from"]?.asDouble, 0.6)
    }

    func testRectTransitionsUseDestinationDimensionsOnEntryAndSourceDimensionsOnExit() {
        let entry = plan("enterSheet", [.string("rect"), .bool(false), .bool(true), .bool(false), rect([0, 0, 60, 90]), rect([10, 20, 300, 180]),
            style(["startAlpha": 0.1, "fade": 0.15, "expand": 0.3])])
        let body = list(entry, "body")
        XCTAssertEqual(body.count, 4)
        XCTAssertEqual(body[0]["duration"]?.asDouble, 0.15)
        XCTAssertEqual(body[2]["from"]?.asDouble, 0.2)
        XCTAssertEqual(body[3]["from"]?.asDouble, 0.5)
        let exit = list(plan("exitSheet", [rect([10, 20, 300, 180]), rect([0, 0, 60, 90]), style(["dismiss": 0.25])]), "body")
        XCTAssertEqual(exit[1]["to"]?.asDouble, 0.2)
        XCTAssertEqual(exit[2]["to"]?.asDouble, 0.5)
        let empty = list(plan("exitSheet", [rect([0, 0, 0, 0]), rect([1, 1, 90, 90]), style(["dismiss": 0.25])]), "body")
        XCTAssertEqual(empty[1]["to"]?.asDouble, 1)
        XCTAssertEqual(empty[2]["to"]?.asDouble, 1)
    }

    func testPreviewOnlyReservesEscapeAndOtherSheetsStillBlockInput() {
        func enabled(_ values: [Value]) -> Set<String> {
            Set(plan("modalBindings", values).compactMap { $0.value == .bool(true) ? $0.key : nil })
        }
        let sheet: Set<String> = ["escape", "enter", "responder", "blocks"]
        XCTAssertEqual(enabled([true, false, false, true, true, false]), sheet)
        XCTAssertEqual(enabled([true, false, false, false, .null, true]), sheet)
        XCTAssertEqual(enabled([true, true, false, false, .null, false]), sheet.union(["any"]))
        XCTAssertEqual(enabled([true, false, false, false, .null, false]), ["preview", "escape"])
        XCTAssertEqual(enabled([false, true, true, true, true, false]), ["pointer"])
    }

    func testInputHandlesEscapeDelegatesEnterAndProtectsNonClosableSheets() {
        func input(_ event: String, _ handles: Bool, _ redirect: Bool, _ closing: Bool, _ closable: Bool, _ accepts: Bool, _ cancels: Bool, loading: Bool? = nil) -> LoomRecord {
            plan("modalInput", [.string(event), .bool(handles), .bool(redirect), .bool(closing), .bool(closable), .bool(accepts), .bool(cancels),
                loading.map { .record(["loading": .bool($0)]) } ?? .null])
        }
        let busyEnter = input("enter", true, false, false, true, true, false, loading: true)
        XCTAssertEqual(busyEnter["action"], .string("ignore"))
        XCTAssertEqual(busyEnter["consume"], .bool(true))
        XCTAssertEqual(input("accept", true, false, false, true, true, false, loading: true)["action"], .string("ignore"))
        let escape = input("escape", true, false, false, true, false, false)
        XCTAssertEqual(escape["action"], .string("askEscape"))
        XCTAssertEqual(escape["consume"], .bool(true))
        XCTAssertEqual(input("rejected", true, false, false, false, false, false)["action"], .string("ignore"))
        XCTAssertEqual(input("rejected", true, false, false, true, false, false)["action"], .string("close"))
        XCTAssertEqual(input("enter", true, false, false, true, false, false)["action"], .string("askReturn"))
        XCTAssertEqual(input("background", true, true, false, true, false, false)["action"], .string("ignore"))
        let pointer = input("pointer", false, true, false, false, false, false)
        XCTAssertEqual(pointer["action"], .string("close"))
        XCTAssertNotEqual(pointer["consume"], .bool(true))
        XCTAssertEqual(input("accept", true, false, false, true, true, false)["action"], .string("accept"))
        XCTAssertEqual(input("cancel", true, false, false, true, true, false)["action"], .string("close"))
        XCTAssertEqual(input("background", true, false, true, true, false, false)["action"], .string("ignore"))
    }

    func testFocusIsPreservedClearedOrTransferred() {
        XCTAssertEqual(plan("modalFocus", [.null])["focus"], .string("preserve"))
        XCTAssertEqual(plan("modalFocus", [.bool(false)])["focus"], .string("clear"))
        XCTAssertEqual(plan("modalFocus", [.bool(true)])["focus"], .string("controller"))
    }

    func testMetricsFollowTheInstalledTokens() {
        defer { LoomDocumentModal.installLayoutTokens([:]) }
        XCTAssertEqual(LoomDocumentModal.metrics["morphCorner"]?.asDouble, 10)
        XCTAssertEqual(LoomDocumentModal.metrics["resizeCurve"], .string("easeOut"))
        LoomDocumentModal.installLayoutTokens(["modalMorphCornerRadius": 8, "modalResize": 300])
        XCTAssertEqual(LoomDocumentModal.metrics["morphCorner"]?.asDouble, 8)
        XCTAssertEqual(LoomDocumentModal.metrics["resize"]?.asDouble, 0.3)
    }

    func testPositioningAccountsForWindowInsetsAndStandaloneViews() {
        let root = plan("modalRoot", [rect([3, 4, 500, 340]), .double(12), .bool(true), rect([0, 0, 120, 60])])
        XCTAssertEqual(root.frame("rect"), CGRect(x: 15, y: 16, width: 476, height: 316))
        XCTAssertEqual(root.frame("initial"), CGRect(x: 3, y: 4, width: 500, height: 340))
        XCTAssertEqual(root["corner"]?.asDouble, 12)
        XCTAssertEqual(plan("modalStandalone", [rect([0, 0, 501, 341]), rect([0, 0, 120, 60])]).frame("rect"), CGRect(x: 191, y: 141, width: 120, height: 60))
    }

    func testLayerFadesWinOverMorphsAndOnlyEligibleSheetsConsumeSnapshots() {
        func presentation(_ kind: String, _ reduced: Bool, _ full: Bool, _ below: Bool, _ overlay: Bool, _ layer: Double?, _ source: Bool, _ region: Bool, _ dynamic: Bool, _ placed: Bool) -> LoomRecord {
            plan("modalPresentation", [.string(kind), .bool(true), .bool(reduced), .bool(full), .bool(below), .bool(overlay), layer.map(Value.double) ?? .null,
                .bool(source), .bool(region), .bool(dynamic), .bool(placed)])
        }
        let layered = presentation("bottom", false, false, false, false, 200, true, true, false, true)
        XCTAssertEqual(layered["layer"]?.asDouble, 0.2)
        XCTAssertEqual(layered["source"], .bool(false))
        XCTAssertEqual(layered["region"], .bool(false))
        XCTAssertEqual(layered["snapshot"], .bool(false))
        XCTAssertEqual(layered["resize"], .string("clip"))
        let snapshot = presentation("bottom", false, false, false, false, nil, false, false, true, false)
        XCTAssertEqual(snapshot["snapshot"], .bool(true))
        XCTAssertEqual(snapshot["measure"], .bool(true))
        XCTAssertEqual(snapshot["resize"], .string("measure"))
        let rectMorph = presentation("rect", false, false, false, false, 200, true, false, false, false)
        XCTAssertEqual(rectMorph["layer"], .null)
        XCTAssertEqual(rectMorph["source"], .bool(true))
        XCTAssertEqual(rectMorph["snapshot"], .bool(false))
        let reduced = presentation("bottom", true, false, false, false, nil, true, false, false, false)
        XCTAssertEqual(reduced["source"], .bool(false))
        XCTAssertEqual(reduced["snapshot"], .bool(false))
        XCTAssertEqual(reduced["ordinary"], .bool(false))
        let standalone = presentation("bottom", false, true, true, true, 200, true, false, false, false)
        XCTAssertEqual(standalone["standalone"], .string("above"))
        XCTAssertEqual(standalone["layer"], .null)
        XCTAssertEqual(standalone["source"], .bool(false))
        XCTAssertEqual(standalone["initial"], .string("window"))
        func landing(_ common: Bool, _ reduced: Bool) -> LoomRecord {
            plan("modalLanding", [.bool(common), .bool(true), .bool(reduced), .bool(false), .bool(false), .null, .bool(true), .bool(false)])
        }
        XCTAssertEqual(landing(true, false)["source"], .bool(true))
        XCTAssertEqual(landing(true, false)["stored"], .bool(true))
        XCTAssertEqual(landing(true, false)["region"], .bool(false))
        XCTAssertEqual(landing(true, true)["stored"], .bool(false))
        XCTAssertEqual(landing(false, false)["stored"], .bool(false))
    }
}

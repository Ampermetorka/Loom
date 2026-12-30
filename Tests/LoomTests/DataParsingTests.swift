import Foundation
import LoomCompiler
import XCTest
@testable import LoomCore

final class DataParsingTests: XCTestCase {
    private func seconds(_ value: Value) -> Double? {
        guard case let .record(record) = value, record.count == 1 else { return nil }
        return record["seconds"]?.asDouble
    }

    func testInstantValueZoneAndDayRange() throws {
        func iso(_ value: Value) -> Value { VM.call(.dateFormat, [value], nil) }
        XCTAssertEqual(iso(["seconds": 100]), "1970-01-01T00:01:40Z")
        XCTAssertEqual(iso(["seconds": .double(100.5)]), "1970-01-01T00:01:40.500Z")
        XCTAssertEqual(iso(["seconds": "100"]), .null)
        XCTAssertEqual(iso(["seconds": 100, "extra": 1]), .null)
        XCTAssertEqual(iso(["seconds": .double(-62_135_596_801)]), .null)
        XCTAssertEqual(iso(["seconds": .double(253_402_300_800.999)]), .null)

        XCTAssertEqual(LoomDate.zone(.null)?.secondsFromGMT(), 0)
        XCTAssertEqual(LoomDate.zone(.string("UTC"))?.secondsFromGMT(), 0)
        XCTAssertEqual(LoomDate.zone(.string("Asia/Tokyo"))?.secondsFromGMT(), 9 * 3600)
        XCTAssertNotNil(LoomDate.zone(.string("America/New_York")))
        XCTAssertNotNil(LoomDate.zone(.string("Etc/GMT+5")))
        XCTAssertNotNil(LoomDate.zone(.string("Etc/GMT-5")))
        XCTAssertNotNil(LoomDate.zone(.string("America/Argentina/Buenos_Aires")))
        XCTAssertNil(LoomDate.zone(.int(0)))
        XCTAssertNil(LoomDate.zone(.string("America/New York")))
        XCTAssertNil(LoomDate.zone(.string("No/SuchZone")))
        XCTAssertNil(LoomDate.zone(.string(String(repeating: "A", count: 65))))

        let days = [
            (1710072000, "America/New_York", 23),
            (1730635200, "America/New_York", 25),
            (1710498030, "UTC", 24)
        ]
        for (day, zone, hours) in days {
            let range = try XCTUnwrap(VM.call(.dateDayRange, [.record(["seconds": .int(day)]), .string(zone)], nil).asList)
            XCTAssertEqual(range.count, 2)
            let start = try XCTUnwrap(range.first.flatMap(seconds))
            let end = try XCTUnwrap(range.last.flatMap(seconds))
            XCTAssertEqual(end - start, Double(hours * 3600))
        }
    }

    func testDateHelpersAreThreadSafeUnderConcurrentCalls() throws {
        let instant = Value.record(["seconds": .double(1_710_498_030.25)])
        func range(_ zone: String) -> [Value]? {
            VM.call(.dateDayRange, [instant, .string(zone)], nil).asList
        }
        let expectedNYRange = try XCTUnwrap(range("America/New_York"))
        let expectedTokyoRange = try XCTUnwrap(range("Asia/Tokyo"))
        let lock = NSLock()
        var failures: [String] = []
        func fail(_ message: String) {
            lock.lock()
            failures.append(message)
            lock.unlock()
        }
        DispatchQueue.concurrentPerform(iterations: 6) { worker in
            for _ in 0..<60 {
                if range("America/New_York") != expectedNYRange {
                    fail("ny \(worker)")
                }
                if range("Asia/Tokyo") != expectedTokyoRange {
                    fail("tokyo \(worker)")
                }
            }
        }
        XCTAssertEqual(failures, [])
    }

    func testTypedJSONDecodingUsesTheDocumentModuleTypeScope() throws {
        let schema = "type Ticket { title: string }"
        let sample = #"""
        Text(jsonDecode("{\"title\":\"Ready\"}", Ticket)?.title ?? "Invalid")
        """#
        let control = try LoomCompiler.compile(schema + "\n" + sample)
        XCTAssertEqual(LoomTestPage(document: control).root.style.text, "Ready")
        let resolver: LoomModuleResolver = { path, _ in
            LoomModuleSource(id: path, text: path == "./schema.loom" ? schema : #"""
            import "./schema.loom"
            func title(payload) = jsonDecode(payload, Ticket)?.title ?? "Invalid"
            """#)
        }
        let cases = [
            #"import "./schema.loom""# + "\n" + sample,
            #"import schema from "./schema.loom""# + "\n" + sample.replacingOccurrences(of: "Ticket", with: "schema.Ticket"),
            #"import tools from "./tools.loom"; Text(tools.title("{\"title\":\"Ready\"}"))"#,
        ]
        for source in cases {
            do {
                let document = try LoomCompiler.compile(source, modules: resolver)
                XCTAssertEqual(LoomTestPage(document: document).root.style.text, "Ready", source)
            } catch {
                XCTFail("\(source) failed with \(error)")
            }
        }
    }

    func testRootAnnotationsMatchPayloadEnumsImportedFromModules() throws {
        let resolver: LoomModuleResolver = { path, _ in
            LoomModuleSource(id: path, text: "export enum Status { idle, done(string) }")
        }
        let sources = [
            """
            state status: Status = Status.done("ok")
            Text(match(status, Status.done, value => value, "fallback"))
            """,
            """
            func label(status: Status) -> string = match(status, Status.done, value => value, "fallback")
            Text(label(Status.done("ok")))
            """,
            """
            type Job { status: Status }
            state job: Job = ["status": Status.done("ok")]
            Text(match(job.status, Status.done, value => value, "fallback"))
            """,
        ]
        for source in sources {
            for (declaration, name) in [("import \"./ui.loom\"", "Status"), ("import ui from \"./ui.loom\"", "ui.Status")] {
                let screen = declaration + "\n" + source.replacingOccurrences(of: "Status", with: name)
                do {
                    let document = try LoomCompiler.compile(screen, modules: resolver)
                    XCTAssertEqual(LoomTestPage(document: document).root.style.text, "ok", screen)
                } catch {
                    XCTFail("\(screen) failed with \(error)")
                }
            }
        }
    }

    func testTypedJSONDecodingAcceptsPayloadEnumsImportedFromModules() throws {
        let source = """
        import "./ui.loom"
        type Job { status: Status }
        state job: Job = ["status": Status.done("ok")]
        Text(jsonDecode(jsonEncode(job) ?? "", Job) == job ? "decoded" : "rejected")
        """
        let document = try LoomCompiler.compile(source, modules: { path, _ in
            LoomModuleSource(id: path, text: "export enum Status { idle, done(string) }")
        })
        XCTAssertEqual(LoomTestPage(document: document).root.style.text, "decoded")
    }
}

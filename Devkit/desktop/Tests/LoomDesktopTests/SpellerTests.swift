@testable import LoomDesktop
@testable import LoomRenderer
import LoomSpelling
@testable import LoomUI
import XCTest
#if os(Windows)
import ucrt
#endif

final class SpellerTests: XCTestCase {
    func testTheSpellerOfTheHostAnswersOnTheMainThread() throws {
        let folder = try temporaryFolder()
        try "SET UTF-8\n".write(to: folder.appendingPathComponent("en_US.aff"), atomically: true, encoding: .utf8)
        try "1\nhello\n".write(to: folder.appendingPathComponent("en_US.dic"), atomically: true, encoding: .utf8)
        let old = ProcessInfo.processInfo.environment["DICPATH"]
        func look(in folder: String?) {
            #if os(Windows)
            _ = _putenv_s("DICPATH", folder ?? "")
            #else
            if let folder { setenv("DICPATH", folder, 1) } else { unsetenv("DICPATH") }
            #endif
        }
        look(in: folder.path)
        defer {
            look(in: old)
            (Screen.speller, LoomTypesetEditor.speller) = (nil, nil)
        }
        Desktop.installSpeller(inBackground: true)
        let speller = try XCTUnwrap(Screen.speller), loaded = expectation(description: "loaded")
        speller.onChange = {
            XCTAssertTrue(Thread.isMainThread)
            loaded.fulfill()
        }
        XCTAssertEqual(speller.misspellings(in: "hello loomish"), [])
        wait(for: [loaded], timeout: 20)
        XCTAssertEqual(speller.misspellings(in: "hello loomish"), [6..<13])
    }

    func testTheOptionTakesOneTextAlone() throws {
        XCTAssertEqual(try Options(["--spell", "a text"]).spell, "a text")
        XCTAssertThrowsError(try Options(["--spell"]))
        XCTAssertThrowsError(try Options(["screen.loom", "--spell", "a"]))
        XCTAssertThrowsError(try Options(["--spell", "a", "--size", "10x10"]))
    }
}

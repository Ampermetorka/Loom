@testable import LoomDesktop
@testable import LoomRenderer
import LoomSpelling
@testable import LoomUI
import XCTest

final class SpellerTests: XCTestCase {
    func testTheSpellerOfTheHostAnswersOnTheMainThread() throws {
        let folder = try temporaryFolder()
        try "SET UTF-8\n".write(to: folder.appendingPathComponent("en_US.aff"), atomically: true, encoding: .utf8)
        try "1\nhello\n".write(to: folder.appendingPathComponent("en_US.dic"), atomically: true, encoding: .utf8)
        let old = ProcessInfo.processInfo.environment["DICPATH"]
        setenv("DICPATH", folder.path, 1)
        defer {
            if let old { setenv("DICPATH", old, 1) } else { unsetenv("DICPATH") }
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

import HostInput
import PlatformLinux
import PlatformServices
import XCTest
@testable import LinuxPortal

final class ClipboardTests: XCTestCase {
    func testAnotherProgramReturnsWhatWasCopied() throws {
        guard let folder = ProcessInfo.processInfo.environment["LOOM_CLIPBOARD_SMOKE"] else { throw XCTSkip("LOOM_CLIPBOARD_SMOKE is not set") }
        let board = try XCTUnwrap(HostPasteboard.connect(schedule: { $0() }))
        var turn = 0
        func exchange(_ format: String) throws {
            let count = board.changeCount
            turn += 1
            try format.write(toFile: "\(folder)/\(turn)", atomically: true, encoding: .utf8)
            let deadline = Date(timeIntervalSinceNow: 5)
            while board.changeCount == count || board.types.isEmpty, Date() < deadline { usleep(1000) }
            XCTAssertGreaterThan(board.changeCount, count, format)
        }
        func descriptors() -> Int { (try? FileManager.default.contentsOfDirectory(atPath: "/proc/self/fd").count) ?? 0 }

        XCTAssertTrue(board.copy("Привет 👋\nend"))
        try exchange("text/plain;charset=utf-8")
        XCTAssertEqual(board.string(forType: .string), "Привет 👋\nend")
        XCTAssertEqual(board.types, [.string])

        let files = ["/tmp/b name.txt", "/tmp/ф.png", "/tmp/a"].map { URL(fileURLWithPath: $0) }
        XCTAssertTrue(board.writeFileURLs(files))
        try exchange("text/uri-list")
        XCTAssertEqual(board.filePaths, files.map(\.path))

        let large = Data((0..<5_000_000).map { UInt8(truncatingIfNeeded: $0 &* 31) })
        _ = board.declareTypes([.png])
        XCTAssertTrue(board.setData(large, forType: .png))
        try exchange("image/png")
        XCTAssertEqual(board.data(forType: .png), large)
        XCTAssertNil(board.data(forType: PlatformPasteboardType("com.compuserve.gif")))

        let before = descriptors()
        for _ in 0..<100 { XCTAssertEqual(board.data(forType: .png)?.count, large.count) }
        XCTAssertLessThanOrEqual(descriptors(), before)

        let picture = try XCTUnwrap(PlatformImage(width: 1, height: 1, pixels: PlatformPixels(premultipliedRGBA: Data([128, 0, 0, 128]))))
        XCTAssertTrue(board.copyImage(picture))
        try exchange("image/png")
        XCTAssertEqual(board.data(forType: .png)?.prefix(8), Data([137, 80, 78, 71, 13, 10, 26, 10]))

        _ = board.clearContents()
        try exchange("empty")
        XCTAssertEqual(board.string(forType: .string), "empty")
    }

    func testWithoutAClipboardTheInstalledPlatformKeepsItsPasteboard() {
        let base = Platform.current
        let platform = LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: LinuxIdleTime(isWaylandSession: false, mutter: { nil }, screenSaver: { nil }))
        XCTAssertTrue(platform.pasteboard === base.pasteboard)
    }
}

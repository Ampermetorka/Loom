import LoomCompiler
import LoomCore
import XCTest
@testable import LoomDesktop
@testable import LoomRenderer

final class WindowPlaceTests: DocumentsCase {
    private var asked: [Bool?] = []

    override func setUp() {
        hold(Desktop.turnFullScreen, { [weak self] in self?.asked.append($0) }) { Desktop.turnFullScreen = $0 }
    }

    private func show(trust: LoomTrust) throws {
        size = CGSize(width: 300, height: 200)
        let document = try LoomCompiler.compile(#"""
        VStack {
            Button("Toggle") { emit("fullScreen") }.id("toggle")
            Button("On") { emit("fullScreen", true) }.id("on")
            Button("Off") { emit("fullScreen", false) }.id("off")
            Button("Wrong") { emit("fullScreen", "yes") }.id("wrong")
        }
        """#)
        Desktop.screen = try Desktop.start(with: Screen(document: document, title: "Film", size: size, state: [:], trust: trust))
        draw()
    }

    func testADocumentTurnsFullScreen() throws {
        try show(trust: .app)
        try ["toggle", "on", "off", "wrong"].forEach(tap)
        XCTAssertEqual(asked, [nil, true, false])
    }

    func testAUserDocumentCannotTurnFullScreen() throws {
        try show(trust: .user)
        try ["toggle", "on"].forEach(tap)
        XCTAssertEqual(asked, [])
    }

    func testAWindowThatIsNotOpenLeavesTheOthersAlone() {
        HostWindow(id: 77).setFullScreen(true)
        XCTAssertEqual(asked, [])
        Desktop.main.setFullScreen(true)
        XCTAssertEqual(asked, [true])
    }
}

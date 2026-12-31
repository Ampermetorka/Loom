import Foundation
import XCTest
@testable import LinuxPortal

final class DesktopEntriesTests: XCTestCase {
    private let root = NSTemporaryDirectory() + "loom-desktop-entries-" + UUID().uuidString
    private var former: [String: String?] = [:]

    override func setUpWithError() throws {
        try FileManager.default.createDirectory(atPath: root, withIntermediateDirectories: false)
        for (name, value) in ["XDG_CONFIG_HOME": "/config", "XDG_DATA_HOME": "/data", "XDG_DATA_DIRS": "/system", "SNAP": ""] {
            former.updateValue(getenv(name).map { String(cString: $0) }, forKey: name)
            setenv(name, value.isEmpty ? "" : root + value, 1)
        }
    }

    override func tearDownWithError() throws {
        for (name, value) in former {
            if let value { setenv(name, value, 1) } else { unsetenv(name) }
        }
        try FileManager.default.removeItem(atPath: root)
    }

    private func read(_ path: String) throws -> String { try String(contentsOfFile: root + path, encoding: .utf8) }

    func testRegistrationCarriesEveryTextToItsEntry() throws {
        HostDesktopEntries.register(executable: "/opt/T/t", scheme: "tg", handlerFile: "handler.desktop", installedFile: "installed.desktop",
                                    handlerTitle: "Handler", shareFile: "share.desktop", shareTitle: "Share", shareOption: "--share",
                                    shareMarker: root + "/marker", shareIcon: "/opt/T/icon.png", home: root + "/home")

        XCTAssertEqual(try read("/data/applications/handler.desktop"),
                       "[Desktop Entry]\nType=Application\nName=Handler\nExec=/opt/T/t %u\nTryExec=/opt/T/t\nNoDisplay=true\nMimeType=x-scheme-handler/tg;\n")
        XCTAssertEqual(try read("/data/applications/share.desktop"),
                       "[Desktop Entry]\nType=Application\nName=Share\nTryExec=/opt/T/t\nExec=\"/opt/T/t\" --share %F\nIcon=/opt/T/icon.png\nTerminal=false\nStartupWMClass=telegram\n")
        XCTAssertTrue(try read("/config/mimeapps.list").contains("x-scheme-handler/tg=handler.desktop;"))
        XCTAssertEqual(try read("/marker"), "/opt/T/t")
    }

    func testAutostartIsSetReadAndRemoved() {
        func autostart(_ on: Bool? = nil) -> Bool {
            HostDesktopEntries.autostart(executable: "/opt/T/t", file: "start.desktop", title: "T", on: on, home: root + "/home")
        }
        XCTAssertFalse(autostart())
        XCTAssertTrue(autostart(true))
        XCTAssertTrue(autostart())
        XCTAssertFalse(autostart(false))
        XCTAssertFalse(FileManager.default.fileExists(atPath: root + "/config/autostart/start.desktop"))
    }
}

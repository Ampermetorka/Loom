#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices
import XCTest
@testable import WindowsClipboard

final class NetworkTests: XCTestCase {
    func testThePlatformReportsTheConnectionInUse() {
        let saved = Platform.current
        defer { Platform.install(saved) }
        WindowsPlatform.install()
        XCTAssertTrue(Platform.current.network is HostNetwork)
        let state = loom_network_state()
        let reported = expectation(description: "path")
        let observation = Platform.current.network.observePath(on: .global()) {
            XCTAssertEqual($0.isConnected, state.connected)
            XCTAssertEqual($0.isMetered, state.metered)
            XCTAssertEqual($0.address, HostAddress.current())
            reported.fulfill()
        }
        wait(for: [reported], timeout: 10)
        observation.cancel()
    }

    func testAnotherAddressIsReportedWhileTheConnectionStaysUp() {
        let saved = Platform.current
        defer { Platform.install(saved) }
        let cable = Data([10, 0, 0, 2]), radio = Data([192, 168, 1, 7])
        var address = cable
        WindowsPlatform.install(address: { address })
        let first = expectation(description: "cable"), second = expectation(description: "radio")
        var addresses: [Data?] = []
        let observation = Platform.current.network.observePath(on: .main) { path in
            addresses.append(path.address)
            (path.address == cable ? first : second).fulfill()
        }
        defer { observation.cancel() }
        wait(for: [first], timeout: 10)
        address = radio
        HostNetwork.changed()
        wait(for: [second], timeout: 10)
        XCTAssertEqual(addresses, [cable, radio])
    }
}
#endif

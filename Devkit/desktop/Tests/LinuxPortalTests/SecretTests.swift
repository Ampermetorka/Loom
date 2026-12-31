import PlatformLinux
import PlatformServices
import XCTest
@testable import LinuxPortal

final class SecretTests: XCTestCase {
    func testSecretsSurviveInTheKeyring() throws {
        guard ProcessInfo.processInfo.environment["LOOM_SECRETS_SMOKE"] == "1" else { throw XCTSkip("needs a Secret Service") }
        XCTAssertTrue(LinuxPlatform.install())
        let secrets = Platform.current.secrets, service = "loom-\(UUID().uuidString)"
        XCTAssertTrue(secrets is SecretServiceSecrets)
        XCTAssertEqual(try secrets.accounts(service: service), [])
        XCTAssertFalse(try secrets.replace(Data([1]), service: service, account: "a"))

        let large = Data((0..<1_000_000).map { UInt8(truncatingIfNeeded: $0) })
        try secrets.add(Data([0, 255, 10]), service: service, account: "a")
        try secrets.add(large, service: service, account: "ключ")
        try secrets.add(Data(), service: service, account: "empty")
        XCTAssertThrowsError(try secrets.add(Data([1]), service: service, account: "a")) { XCTAssertEqual($0 as? PlatformSecretsError, .duplicate) }

        let bus = try XCTUnwrap(HostSecretBus.connect())
        let other = SecretServiceSecrets(bus: bus)
        XCTAssertEqual(try other.accounts(service: service), ["a", "empty", "ключ"])
        XCTAssertEqual(try other.read(service: service, account: "a"), Data([0, 255, 10]))
        XCTAssertEqual(try other.read(service: service, account: "ключ"), large)
        XCTAssertEqual(try other.read(service: service, account: "empty"), Data())
        XCTAssertTrue(try other.replace(Data([7]), service: service, account: "a"))
        XCTAssertEqual(try secrets.read(service: service, account: "a"), Data([7]))

        for account in try secrets.accounts(service: service) { try secrets.remove(service: service, account: account) }
        XCTAssertEqual(try secrets.accounts(service: service), [])
        XCTAssertNil(try secrets.read(service: service, account: "a"))
    }

    func testWithoutAKeyringTheInstalledPlatformKeepsItsSecrets() {
        let base = Platform.current
        let platform = LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: { TimeInterval(0) })
        XCTAssertEqual(platform.secrets is SecretServiceSecrets, base.secrets is SecretServiceSecrets)
    }
}

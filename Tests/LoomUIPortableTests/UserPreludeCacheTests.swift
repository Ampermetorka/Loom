import XCTest
import LoomCore
@testable import LoomUI

final class UserPreludeCacheTests: XCTestCase {
    private typealias Build = LoomUserPrelude.Build

    private let build = Build(abi: "abi-1", trust: .app, refusesSensitive: false)

    func testACacheKeyNamesEverythingACopyDependsOn() {
        func key(_ build: Build, id: String = "a", source: String = "Text(1)", prelude: String = "p", keepsSensitive: Bool = false) -> String {
            build.cacheKey(id: id, source: Data(source.utf8), prelude: prelude, keepsSensitive: keepsSensitive)
        }
        let user = Build(abi: "abi-1", trust: .user, refusesSensitive: true)
        let parts = ["loom-user-prelude-v\(LoomUserPrelude.cacheVersion)", "abi-1", "trust 1", "refuses sensitive", "a", "p", LoomOverrideRecord.sha256("Text(1)")]
        XCTAssertEqual(key(user), LoomOverrideRecord.sha256(parts.joined(separator: "\n")))
        XCTAssertEqual(key(build), key(build, keepsSensitive: true))
        let keys = [
            key(user), key(user, keepsSensitive: true), key(user, id: "b"), key(user, source: "Text(2)"), key(user, prelude: "q"),
            key(Build(abi: "abi-2", trust: .user, refusesSensitive: true)), key(Build(abi: "abi-1", trust: .app, refusesSensitive: true)),
        ]
        XCTAssertEqual(Set(keys).count, keys.count)
    }
}

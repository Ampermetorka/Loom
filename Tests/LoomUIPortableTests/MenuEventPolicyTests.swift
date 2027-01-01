import CLoomBridge
import LoomCore
@testable import LoomUI
import XCTest

final class MenuEventPolicyTests: XCTestCase {
    private final class Owner {}

    private func context(_ flags: WritableKeyPath<LoomMenuContext, Bool>...) -> LoomMenuContext {
        var context = LoomMenuContext()
        context.routed = true
        for flag in flags { context[keyPath: flag] = true }
        return context
    }

    func testKeepOpenTokenSelectsLastMatchConsumesOnceAndUsesWeakReference() {
        let first = Owner()
        let second = Owner()
        let third = Owner()
        var token = LoomMenuKeepOpenToken<Owner>()

        token.arm(from: [first, second, third]) { $0 !== third }
        XCTAssertFalse(token.consume(for: first))
        token.arm(from: [third]) { _ in false }
        XCTAssertTrue(token.consume(for: second))
        XCTAssertFalse(token.consume(for: second))

        weak var weakOwner: Owner?
        do {
            let ephemeral = Owner()
            weakOwner = ephemeral
            token.arm(from: [ephemeral]) { _ in true }
        }
        XCTAssertNil(weakOwner)
        XCTAssertFalse(token.consume(for: first))
    }

    func testAReleaseUsesTheKeepOpenTokenOnlyWhereItWouldClose() {
        let owner = Owner()
        var token = LoomMenuKeepOpenToken<Owner>()
        token.arm(from: [owner]) { _ in true }
        var interacted = false

        let topPanel = context(\.inMenu, \.top)
        XCTAssertEqual(
            LoomMenuEventPolicy.route(.leftMouseUp, context: topPanel, interacted: &interacted) { token.consume(for: owner) }.action,
            LoomMenuRoutePass
        )
        XCTAssertEqual(
            LoomMenuEventPolicy.route(.leftMouseUp, context: topPanel, interacted: &interacted) { token.consume(for: owner) }.action,
            LoomMenuRouteCloseAsync
        )
        XCTAssertFalse(interacted)

        token.arm(from: [owner]) { _ in true }
        let clickOutside = context(\.parentEvent)
        XCTAssertEqual(
            LoomMenuEventPolicy.route(.rightMouseUp, context: clickOutside, interacted: &interacted) { token.consume(for: owner) }.action,
            LoomMenuRoutePass
        )
        XCTAssertTrue(interacted)
        XCTAssertTrue(token.consume(for: owner))

        token.arm(from: [owner]) { _ in true }
        let closing = LoomMenuEventPolicy.route(.leftMouseUp, context: clickOutside, interacted: &interacted) { token.consume(for: owner) }
        XCTAssertEqual(closing.action, LoomMenuRouteClose)
        XCTAssertFalse(closing.swallow)
        XCTAssertFalse(token.consume(for: owner))
    }
}

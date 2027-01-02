import Foundation

public enum DocumentWindowInput {
    public enum Phase: String {
        case none = "", began, changed, ended, cancelled
    }

    case scroll(dx: Double, dy: Double, phase: Phase, precise: Bool, momentum: Bool)
    case primary(control: Bool)
    case context
}

public protocol DocumentEventHost: AnyObject {
    var runtime: LoomRustSession { get }
    var documentLiveScroll: Element? { get set }
    var observesLiveScroll: Bool { get }
    func liveScrolled(_ e: Element, started: Bool)
    func updateNow()
}

public extension DocumentEventHost {
    var observesLiveScroll: Bool { false }
    func liveScrolled(_ e: Element, started: Bool) {}

    static var wheelRest: Double { 0.1 }
    static var liveScrollHandler: String { "liveScroll" }
    static var windowInputHandler: String { "windowInput" }

    func reportWindowInput(_ input: DocumentWindowInput, over: Bool) {
        let arguments: [Value]
        switch input {
        case let .scroll(dx, dy, phase, precise, momentum):
            arguments = [.string("scroll"), .double(runtime.root.rightToLeft ? -dx : dx), .double(dy), .string(phase.rawValue), .bool(precise), .bool(over), .bool(momentum)]
        case .primary, .context:
            let kind = if case .primary(control: false) = input { "press" } else { "menu" }
            arguments = [.string(kind), .double(0), .double(0), .string(""), .bool(false), .bool(over), .bool(false)]
        }
        if runtime.handle(Self.windowInputHandler, arguments), runtime.hasPendingChanges { updateNow() }
    }
}

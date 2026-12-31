import Foundation
import LoomApp; import LoomCore
import LoomNavigation

public enum LoomModalMorphContext {
    public struct Snapshot {
        public let image: LoomPixelImage
        public let screenRect: CGRect

        public init(image: LoomPixelImage, screenRect: CGRect) {
            self.image = image
            self.screenRect = screenRect
        }
    }

    public private(set) static var currentRegion: (() -> InteractionContentAnchor.Region?)?
    private(set) static var source: (() -> AnyObject?)?
    private static var pending: (snapshot: Snapshot, time: TimeInterval)?
    private static var generation = 0
    private static weak var owner: LoomHost?
    private(set) static var ownerTime: TimeInterval = 0

    public static func withRegion<Result>(_ region: (() -> InteractionContentAnchor.Region?)?, perform action: () throws -> Result) rethrows -> Result {
        let previous = currentRegion
        currentRegion = region
        defer { currentRegion = previous }
        return try action()
    }

    public static func withSource<Result>(_ source: (() -> AnyObject?)?, perform action: () throws -> Result) rethrows -> Result {
        let previous = self.source
        self.source = source
        defer { self.source = previous }
        return try action()
    }

    public static func withSource<Result>(host: AnyObject?, perform action: () throws -> Result) rethrows -> Result {
        guard let host = host as? LoomHost else { return try action() }
        return try withSource({ [weak host] in host }, perform: action)
    }

    public static func register(image: LoomPixelImage, screenRect: CGRect) {
        let expire = store(Snapshot(image: image, screenRect: screenRect))
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.45, execute: expire)
    }

    static func store(_ snapshot: Snapshot, at time: TimeInterval = Date.timeIntervalSinceReferenceDate) -> () -> Void {
        generation += 1
        pending = (snapshot, time)
        return { [generation] in
            if generation == self.generation { clear() }
        }
    }

    public static func clear() { pending = nil }

    public static func consumeSnapshot() -> Snapshot? {
        consumeSnapshot(at: Date.timeIntervalSinceReferenceDate)
    }

    static func consumeSnapshot(at time: TimeInterval) -> Snapshot? {
        guard let pending else { return nil }
        self.pending = nil
        let size = pending.snapshot.screenRect.size
        let plan = LoomDocumentModal.evaluate("modalSnapshot", [.double(time - pending.time),
            .double(size.width), .double(size.height)])
        return plan["accept"] == .bool(true) ? pending.snapshot : nil
    }

    public static func registerOwner(_ host: LoomHost) {
        owner = host.ownsMorphs ? host : nil
        ownerTime = Date.timeIntervalSinceReferenceDate
    }

    public static func clearOwner(_ host: LoomHost) {
        if owner === host { owner = nil }
    }

    public static func consumeOwner() -> LoomPlatformView? {
        consumeOwner(at: Date.timeIntervalSinceReferenceDate) { $0.attachedBounds }
    }

    static func consumeOwner(at time: TimeInterval, attachedBounds: (LoomHost) -> CGRect?) -> LoomPlatformView? {
        guard let owner else { return nil }
        defer { self.owner = nil }
        guard LoomDocumentModal.evaluate("modalOwner", [.double(time - ownerTime)])["accept"] == .bool(true),
              let bounds = attachedBounds(owner), LoomDocumentModal.usable(bounds) else { return nil }
        return owner as? LoomPlatformView
    }

    static func picture(of host: LoomHost, _ rect: CGRect) -> LoomPixelImage? {
        LoomModalMorph.controlImage(host, rect: rect)
    }

    public static var current: (() -> LoomPlatformView?)? {
        source.map { source in { source() as? LoomPlatformView } }
    }
}

extension LoomDocumentModal {
    static func usable(_ rect: CGRect) -> Bool {
        evaluate("modalSource", [.double(rect.size.width), .double(rect.size.height)])["accept"] == .bool(true)
    }
}

extension LoomHost {
    package var ownsMorphs: Bool { self is LoomAttributedText || self is LoomPresentationHost }
    package var attachedBounds: CGRect? { owningWindow == nil ? nil : bounds }
}

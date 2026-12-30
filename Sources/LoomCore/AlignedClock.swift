import Foundation

public final class LoomAlignedClock {
    public static let clockDidChange = Notification.Name("NSSystemClockDidChangeNotification")

    private let token: NSObjectProtocol

    init(_ ring: @escaping () -> Void) {
        token = NotificationCenter.default.addObserver(forName: Self.clockDidChange, object: nil, queue: .main) { _ in ring() }
    }

    deinit { NotificationCenter.default.removeObserver(token) }
}

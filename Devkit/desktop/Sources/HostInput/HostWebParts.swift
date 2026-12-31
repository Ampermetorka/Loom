#if LOOM_PLATFORM_SERVICES
import Foundation
import PlatformServices

public final class HostWebHistoryItem: PlatformWebHistoryItem {
    public let number: Int

    public init(_ number: Int) { self.number = number }

    public static func items(_ numbers: [Int], known: [HostWebHistoryItem]) -> [HostWebHistoryItem] {
        let known = Dictionary(known.map { ($0.number, $0) }, uniquingKeysWith: { first, _ in first })
        return numbers.map { known[$0] ?? HostWebHistoryItem($0) }
    }
}

public final class HostWebLoads {
    private final class Load: PlatformWebLoad {}

    private var loads: [UInt32: () -> Load?] = [:]
    private var last: UInt32 = 0

    public init() {}

    public func start() -> (number: UInt32, load: PlatformWebLoad) {
        let load = Load()
        last += 1
        loads[last] = { [weak load] in load }
        return (last, load)
    }

    public func load(_ number: UInt32) -> PlatformWebLoad {
        if let load = loads[number]?() { return load }
        loads = loads.filter { $0.key <= last && $0.value() != nil }
        let load = Load()
        loads[number] = { load }
        return load
    }
}

public final class HostWebLoaders {
    private let loaders: [String: PlatformWebViewSetup.Loader]
    private var served: [UInt64: PlatformObservation?] = [:]

    public init(_ loaders: [String: PlatformWebViewSetup.Loader]) {
        self.loaders = Dictionary(loaders.map { ($0.key.lowercased(), $0.value) }, uniquingKeysWith: { first, _ in first })
    }

    public func serve(_ address: String, _ ticket: UInt64, _ answer: @escaping (PlatformWebResponse?) -> Void) {
        guard let url = URL(string: address), let loader = url.scheme.flatMap({ loaders[$0.lowercased()] }) else { return answer(nil) }
        served[ticket] = .some(nil)
        let load = loader(url, PlatformReply(fallback: .failure(PlatformWebLoadError.cancelled)) { [weak self] result in
            self?.served.removeValue(forKey: ticket)
            answer(try? result.get())
        })
        if served[ticket] != nil { served[ticket] = load }
    }

    public func cancel() {
        let open = served.values
        served = [:]
        for case let load? in open { load.cancel() }
    }
}

public enum HostWebText {
    public static func options(_ setup: PlatformWebViewSetup, folder: String) -> [String: Any] {
        let store: String
        switch setup.store {
        case .shared: store = "shared"
        case .ephemeral: store = "private"
        case let .profile(id): store = id.uuidString.lowercased()
        }
        return [
            "folder": folder, "store": store, "message": setup.messageName, "schemes": setup.loaders.keys.map { $0.lowercased() }.sorted(),
            "inspectable": setup.isInspectable, "transparent": setup.isTransparent, "scrolls": setup.scrollsVertically,
            "scripts": setup.scripts.map { ["source": $0.source, "end": $0.time == .documentEnd, "main": $0.mainFrameOnly] },
        ]
    }

    public static func json(_ values: [String: Any]) -> String? {
        guard JSONSerialization.isValidJSONObject(values) else { return nil }
        return (try? JSONSerialization.data(withJSONObject: values)).map { String(decoding: $0, as: UTF8.self) }
    }

    public static func value(_ text: String) -> Any? { try? JSONSerialization.jsonObject(with: Data(text.utf8), options: .fragmentsAllowed) }

    public static func origin(_ address: String) -> PlatformWebOrigin? {
        URLComponents(string: address).flatMap { PlatformWebOrigin(scheme: $0.scheme ?? "", host: $0.host ?? "", port: $0.port) }
    }
}
#endif

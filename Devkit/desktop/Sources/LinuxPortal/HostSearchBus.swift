import CLoomHost
import Foundation
import PlatformServices

final class HostSearchBus: PlatformSearchIndex {
    private static let connections = DispatchQueue(label: "loom.search")
    private static let lock = NSLock()
    private static var generation: UInt64 = 0
    private static weak var current: HostSearchBus?
    private let token: UInt64
    private let connection: PlatformBlockObservation
    private var handler: ((PlatformSearchRequest) -> Void)?

    private init(_ token: UInt64) {
        self.token = token
        connection = PlatformBlockObservation {
            HostSearchBus.connections.async { loom_search_disconnect(token) }
        }
    }

    static func install(_ endpoint: (busName: String, objectPath: String)?) -> HostSearchBus? {
        lock.withLock {
            current?.connection.cancel()
            current = nil
            guard let endpoint, endpoint.busName != "org.gnome.Shell",
                  !endpoint.busName.utf8.contains(0), !endpoint.objectPath.utf8.contains(0) else { return nil }
            generation += 1
            let index = HostSearchBus(generation)
            current = index
            connections.async { [token = generation] in
                loom_search_connect(endpoint.busName, endpoint.objectPath, token) { token, ids, terms in
                    let index = HostSearchBus.lock.withLock { HostSearchBus.current }
                    guard index?.token == token else { return }
                    index?.onRequest?(ids.words.first.map { .open(id: $0, terms: terms.words) } ?? .search(terms: terms.words))
                }
            }
            return index
        }
    }

    var onRequest: ((PlatformSearchRequest) -> Void)? {
        get { Self.lock.withLock { handler } }
        set { Self.lock.withLock { handler = newValue } }
    }

    func remove(ids: [String]) { publish(ids.lazy.map { ($0, nil) }) }

    func update(_ entries: [PlatformSearchEntry]) { publish(entries.lazy.map { ($0.id, $0) }) }

    private func publish(_ entries: some Sequence<(String, PlatformSearchEntry?)>) {
        var bytes = [UInt8]()
        func append(_ data: some Collection<UInt8>) -> LoomSearchRange {
            let start = bytes.count
            bytes.append(contentsOf: data)
            return LoomSearchRange(offset: start, length: bytes.count - start)
        }
        var cache = PlatformSearchThumbnailCache<(Int32, Int32, LoomSearchRange)>()
        let rows = entries.map { id, entry in
            var row = LoomSearchRow(id: append(id.utf8), name: .init(), detail: .init(), pixels: .init(), width: 0, height: 0, remove: entry == nil)
            guard let entry else { return row }
            row.name = append(entry.title.utf8)
            row.detail = append(entry.detail.utf8)
            if let icon = cache.thumbnail(for: entry.thumbnail, make: { image in
                let longest = max(image.width, image.height, 64)
                let w = max(1, image.width * 64 / longest), h = max(1, image.height * 64 / longest)
                guard let pixels = image.pixels(width: w, height: h, colorSpace: .sRGB) else { return nil }
                return (Int32(w), Int32(h), append(pixels.premultipliedRGBA))
            }) {
                (row.width, row.height, row.pixels) = icon
            }
            return row
        }
        guard Self.lock.withLock({ Self.current === self }) else { return }
        loom_search_publish(token, rows, rows.count, bytes, bytes.count)
    }
}

private extension LoomSearchBytes {
    var words: [String] {
        Data(bytes: data, count: length).split(separator: 0, omittingEmptySubsequences: false).dropLast().map { String(decoding: $0, as: UTF8.self) }
    }
}

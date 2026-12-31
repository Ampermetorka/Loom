import LoomCore

final class MediaPlayers {
    private var sources: [String: LoomMediaSource?] = [:]

    func source(_ name: String) -> LoomMediaSource? {
        if let known = sources[name] { return known }
        let made = LoomMediaSource(name)
        if sources.count > 512 { sources.removeAll() }
        sources[name] = .some(made)
        return made
    }
}

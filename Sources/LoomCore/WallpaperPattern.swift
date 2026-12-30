import Foundation

public struct LoomWallpaperPatternArgs: Equatable {
    public var size: CGSize?
    public var tiled: Bool
    public var blend: Bool
    public var opacity: Float
    public var fromBottom: Bool

    public init(size: CGSize? = nil, tiled: Bool, blend: Bool, opacity: Float, fromBottom: Bool) {
        (self.size, self.tiled, self.blend, self.opacity, self.fromBottom) = (size, tiled, blend, opacity, fromBottom)
    }
}

public final class LoomWallpaperPattern {
    public private(set) var name = ""
    public private(set) var image: LoomPixelImage?
    public var args: LoomWallpaperPatternArgs?
    private var asked = CGSize.zero
    private var cancel: (() -> Void)?
    private var generation = 0

    public init() {}

    deinit { cancel?() }

    public func load(_ next: String, pixels: CGSize, start: (_ done: @escaping (LoomPixelImage?) -> Void) -> (() -> Void)?, arrived: @escaping () -> Void) -> LoomPixelImage? {
        if next == name {
            guard pixels.width > asked.width || pixels.height > asked.height else { return image }
            cancel?()
            cancel = nil
            generation += 1
        } else {
            drop()
            name = next
        }
        asked = pixels
        let current = generation
        var sharpens = image != nil
        var synchronous = true
        let started = start { [weak self] image in
            guard let self, self.generation == current, image != nil || !sharpens else { return }
            sharpens = false
            self.image = image
            if !synchronous { arrived() }
        }
        synchronous = false
        if generation == current { cancel = started } else { started?() }
        return image
    }

    public func drop() {
        guard !name.isEmpty || cancel != nil else { return }
        cancel?()
        cancel = nil
        name = ""
        image = nil
        args = nil
        generation += 1
    }
}

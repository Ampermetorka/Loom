import CLoomHost

final class OwnedDerivedImage {
    private let image: LoomDerivedImage, session = loom_image_session()
    var id: UInt32 { image.id }
    var exists: Bool { session == loom_image_session() }

    convenience init?(_ pixels: [UInt8], width: UInt32) {
        self.init(owning: loom_image_derived_made(pixels, pixels.count, width))
    }

    init?(owning image: LoomDerivedImage) {
        guard image.id != 0 else { return nil }
        self.image = image
    }

    deinit { loom_image_close_derived(image) }
}

final class LoomDocumentModalImageStore<Image> {
    var images: [String: Image] = [:]
    var base: ((String) -> Image?)?

    func image(named name: String) -> Image? {
        images[name] ?? base?(name)
    }
}

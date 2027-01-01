import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class ImageReleaseTests: LoomUITestCase {
    private final class CachedImages: LoomImageSource {
        var cached: Set<String> = []
        var thumbnails: [String: CGImage] = [:]
        var pending: [(name: String, update: (CGImage?, Bool) -> Void)] = []
        var cancelled = 0

        func handles(_ name: String) -> Bool { name.hasPrefix("photo:") }

        func loadImage(_ name: String, size: CGSize, scale: CGFloat, update: @escaping (CGImage?, Bool) -> Void) -> LoomImageRequest? {
            if cached.contains(name) {
                update(CachedImages.image(name), false)
            } else {
                pending.append((name, update))
            }
            return LoomImageRequest { [weak self] in self?.cancelled += 1 }
        }

        func thumbnailImage(_ name: String, size: CGSize, scale: CGFloat) -> CGImage? { thumbnails[name] }

        func deliver() {
            let loads = pending
            pending = []
            for load in loads { load.update(CachedImages.image(load.name), false) }
        }

        private static var images: [String: CGImage] = [:]

        static func image(_ name: String, side: Int = 64) -> CGImage {
            let key = "\(name)|\(side)"
            if let image = images[key] { return image }
            let context = CGContext(data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                                    bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue)!
            context.setFillColor(CGColor(srgbRed: CGFloat(name.count % 5) / 5, green: 0.4, blue: 0.7, alpha: 1))
            context.fill(CGRect(x: 0, y: 0, width: side, height: side))
            let image = context.makeImage()!
            images[key] = image
            return image
        }
    }

    private func make(delay: TimeInterval?, images: CachedImages, setsDelay: Bool = true) throws -> (LoomView, NSWindow) {
        images.cached.formUnion(["photo:1", "photo:2"])
        let document = try LoomCompiler.compile("""
        state name = "photo:1"
        VStack(spacing: 0) {
            Image(name).frame(width: 100, height: 100).id("photo")
            Image("photo:2").frame(width: 100, height: 100).id("second")
        }
        """)
        let view = LoomView(document: document, frame: NSRect(x: 0, y: 0, width: 300, height: 300), images: images, rendersInitially: false)
        if setsDelay { view.imageReleaseDelay = delay }
        let window = keepWindow(view)
        view.updateNow()
        return (view, window)
    }

    func testADocumentSetsTheHostOptionsOfItsView() throws {
        let options = LoomView(document: try LoomCompiler.compile("""
        meta imageReleaseDelay = 5
        meta nativesFollowAncestorScale = true
        Rect()
        """))
        XCTAssertEqual(options.imageReleaseDelay, 5)
        XCTAssertTrue(options.nativesFollowAncestorScale)
        let plain = LoomView(document: try LoomCompiler.compile("Rect()"))
        XCTAssertNil(plain.imageReleaseDelay)
        XCTAssertFalse(plain.nativesFollowAncestorScale)
    }

    private func layer(_ view: LoomView, _ id: String = "photo") throws -> ImageLayer {
        try XCTUnwrap(view.element(id: id)?.renderObject as? ImageLayer)
    }

    private func shows(_ layer: CALayer, _ image: CGImage) -> Bool {
        guard let contents = layer.contents else { return false }
        return (contents as AnyObject) === image
    }

    private func spin(_ seconds: TimeInterval) {
        RunLoop.current.run(until: Date().addingTimeInterval(seconds))
    }

    private func wait(_ timeout: TimeInterval = 3, until condition: () -> Bool) -> Bool {
        let deadline = Date().addingTimeInterval(timeout)
        while !condition() && Date() < deadline { spin(0.01) }
        return condition()
    }

    func testAFastFlingLoadsOnlyThePhotosItStopsAt() throws {
        let document = try LoomCompiler.compile("""
        VStack(spacing: 0) {
            ScrollView { List(spacing: 0) { for row in range(2000) key row { Image("photo:" + str(row)).frame(width: 100, height: 50) } } }
                .scrollIndicators(false).fillWidth().fillHeight()
        }
        """)
        for (distance, passes) in [(Int32(-150), true), (-10, false)] {
            let images = CachedImages()
            var context = LoomUIContext(theme: .light, localize: { $0 })
            context.platform.directPage = "feed"
            let app = LoomApplicationPage(id: "feed", document: document, context: context, initialState: [:], frame: CGRect(x: 0, y: 0, width: 200, height: 300), images: images, trust: .app)
            let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
            defer { app.page?.close() }
            keepWindow(host)
            app.startSources()
            host.updateNow()
            let place = host.convert(CGPoint(x: 100, y: 150), to: nil)
            func turn(_ dy: Int32, phase: Int64 = 0, momentum: Int64 = 0) throws {
                try autoreleasepool {
                    let event = try XCTUnwrap(wheel(dy: dy, phase: phase, momentum: momentum, at: ProcessInfo.processInfo.systemUptime).cgEvent)
                    event.location = CGPoint(x: place.x, y: CGDisplayBounds(CGMainDisplayID()).height - place.y)
                    host.scrollWheel(with: try XCTUnwrap(NSEvent(cgEvent: event)))
                    host.updateNow()
                    spin(0.008)
                }
            }
            var offset: CGFloat { host.pageScroll?.scrollOffset.y ?? 0 }
            try turn(0, phase: 1)
            for _ in 0..<4 { try turn(distance, phase: 2) }
            try turn(0, phase: 4)
            try turn(distance, momentum: 1)
            var rests = 0, last = offset
            for _ in 0..<400 where rests < 20 {
                try turn(distance, momentum: 2)
                rests = offset == last ? rests + 1 : 0
                last = offset
            }
            try turn(0, momentum: 3)
            XCTAssertGreaterThan(last, -CGFloat(distance) * 5)
            let asked = Set(images.pending.map(\.name)), passed = Int(last / 50)
            for row in passed...Int((last + 299) / 50) { XCTAssertTrue(asked.contains("photo:\(row)"), "\(row)") }
            if passes { XCTAssertLessThan(asked.count * 3, passed * 2) } else { XCTAssertGreaterThan(asked.count, passed) }
        }
    }

    func testContentsAreDroppedAfterTheDelayOffWindow() throws {
        let images = CachedImages()
        let (view, window) = try make(delay: 0.2, images: images)
        let photo = try layer(view), second = try layer(view, "second")
        XCTAssertTrue(shows(photo, CachedImages.image("photo:1")))
        let detached = Date()
        window.contentView = nil
        XCTAssertNotNil(view.imageReleaseTimer)
        XCTAssertTrue(shows(photo, CachedImages.image("photo:1")))
        XCTAssertTrue(wait { photo.contents == nil && second.contents == nil })
        XCTAssertGreaterThanOrEqual(Date().timeIntervalSince(detached), 0.2)
        XCTAssertTrue(photo.released)
        XCTAssertTrue(second.released)
        XCTAssertEqual(images.cancelled, 2)
        XCTAssertNil(view.imageReleaseTimer)
    }

    func testACacheHitIsRestoredSynchronouslyOnReattach() throws {
        let images = CachedImages()
        let (view, window) = try make(delay: 0.05, images: images)
        let photo = try layer(view)
        window.contentView = nil
        XCTAssertTrue(wait { photo.released })
        CATransaction.begin()
        window.contentView = view
        XCTAssertTrue(shows(photo, CachedImages.image("photo:1")))
        XCTAssertTrue(shows(try layer(view, "second"), CachedImages.image("photo:2")))
        CATransaction.commit()
        XCTAssertFalse(photo.released)
        XCTAssertFalse(view.imagesReleased)
        XCTAssertTrue(images.pending.isEmpty)
    }

    func testACacheMissShowsTheThumbnailThenTheFullImage() throws {
        let images = CachedImages()
        let (view, window) = try make(delay: 0.05, images: images)
        let photo = try layer(view), second = try layer(view, "second")
        window.contentView = nil
        XCTAssertTrue(wait { photo.released && second.released })
        images.cached = []
        let hostThumbnail = CachedImages.image("photo:1", side: 6)
        images.thumbnails["photo:1"] = hostThumbnail
        window.contentView = view
        XCTAssertTrue(shows(photo, hostThumbnail))
        let engineThumbnail = try XCTUnwrap(second.contents.map { $0 as AnyObject })
        XCTAssertEqual(CFGetTypeID(engineThumbnail), CGImage.typeID)
        XCTAssertLessThanOrEqual((engineThumbnail as! CGImage).width, LoomImageThumbnails.side)
        XCTAssertEqual(images.pending.count, 2)
        images.deliver()
        XCTAssertTrue(shows(photo, CachedImages.image("photo:1")))
        XCTAssertTrue(shows(second, CachedImages.image("photo:2")))
    }

    func testHiddenLayersShowingTheSameImageShareTheRestorationThumbnail() throws {
        let images = CachedImages()
        let (view, window) = try make(delay: 0, images: images)
        view.runtime.set("name", .string("photo:2"))
        view.updateNow()
        let first = try layer(view), second = try layer(view, "second")
        let original = CachedImages.image("photo:2")
        XCTAssertTrue(shows(first, original))
        XCTAssertTrue(shows(second, original))

        window.contentView = nil
        XCTAssertTrue(wait { first.released && second.released })
        images.cached = []
        window.contentView = view
        let thumbnail = try XCTUnwrap(first.contents.map { $0 as AnyObject })
        XCTAssertEqual(CFGetTypeID(thumbnail), CGImage.typeID)
        XCTAssertEqual((thumbnail as! CGImage).width, LoomImageThumbnails.side)
        XCTAssertTrue(thumbnail === second.contents.map { $0 as AnyObject })

        XCTAssertEqual(images.pending.count, 2)
        images.deliver()
        XCTAssertTrue(shows(first, original))
        XCTAssertTrue(shows(second, original))
    }

    func testAnOnScreenViewKeepsItsImagesAndAHiddenOneDropsThem() throws {
        let images = CachedImages()
        let (view, _) = try make(delay: 0.05, images: images)
        let photo = try layer(view)
        spin(0.3)
        XCTAssertNil(view.imageReleaseTimer)
        XCTAssertFalse(photo.released)
        XCTAssertTrue(shows(photo, CachedImages.image("photo:1")))
        XCTAssertEqual(images.cancelled, 0)

        view.isHidden = true
        XCTAssertTrue(wait { photo.released })
        XCTAssertNil(photo.contents)
        view.isHidden = false
        XCTAssertTrue(shows(photo, CachedImages.image("photo:1")))
    }

    func testReattachingCancelsTheTimer() throws {
        let images = CachedImages()
        let (view, window) = try make(delay: 0.3, images: images)
        let photo = try layer(view)
        window.contentView = nil
        let timer = try XCTUnwrap(view.imageReleaseTimer)
        spin(0.05)
        window.contentView = view
        XCTAssertFalse(timer.isValid)
        XCTAssertNil(view.imageReleaseTimer)
        spin(0.5)
        XCTAssertFalse(photo.released)
        XCTAssertTrue(shows(photo, CachedImages.image("photo:1")))
        XCTAssertEqual(images.cancelled, 0)
    }

    func testAnImageLoadedWhileReleasedIsDroppedAgain() throws {
        let images = CachedImages()
        images.cached.insert("photo:3")
        let (view, window) = try make(delay: 0.05, images: images)
        let photo = try layer(view)
        window.contentView = nil
        XCTAssertTrue(wait { photo.released })
        view.runtime.set("name", .string("photo:3"))
        view.updateNow()
        XCTAssertTrue(shows(photo, CachedImages.image("photo:3")))
        XCTAssertTrue(wait { photo.released })
        XCTAssertNil(photo.contents)
        window.contentView = view
        XCTAssertTrue(shows(photo, CachedImages.image("photo:3")))
    }

    func testAViewWithTheDefaultDelayNeverDrops() throws {
        XCTAssertNil(LoomView.defaultImageReleaseDelay)
        let images = CachedImages()
        let (view, window) = try make(delay: nil, images: images, setsDelay: false)
        XCTAssertNil(view.imageReleaseDelay)
        let photo = try layer(view)
        window.contentView = nil
        XCTAssertNil(view.imageReleaseTimer)
        view.isHidden = true
        XCTAssertNil(view.imageReleaseTimer)
        spin(0.3)
        XCTAssertFalse(photo.released)
        XCTAssertFalse(view.imagesReleased)
        XCTAssertTrue(shows(photo, CachedImages.image("photo:1")))
        XCTAssertEqual(images.cancelled, 0)
    }

    func testANilDelayNeverDrops() throws {
        let images = CachedImages()
        let (view, window) = try make(delay: nil, images: images)
        let photo = try layer(view)
        window.contentView = nil
        XCTAssertNil(view.imageReleaseTimer)
        spin(0.2)
        XCTAssertFalse(photo.released)
        XCTAssertTrue(shows(photo, CachedImages.image("photo:1")))
    }
}

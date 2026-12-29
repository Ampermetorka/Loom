import Foundation
import LoomApp
import LoomCore

private final class PageImages: LoomImageSource {
    weak var page: Page?
    let version: (String) -> UInt64?
    init(_ page: Page, _ version: @escaping (String) -> UInt64?) { self.page = page; self.version = version }

    func handles(_ name: String) -> Bool { version(name) != nil }
    func contentIdentity(_ name: String) -> String { "\(name):\(version(name) ?? 0)" }
    func imageSize(_ name: String, scale: CGFloat) -> CGSize? { nil }
    func loadImage(_ name: String, size: CGSize, scale: CGFloat, update: @escaping (LoomPixelImage?, Bool) -> Void) -> LoomImageRequest? {
        guard let page, let version = version(name),
              let pixels = LoomRuntimeLimits.bitmap(width: size.width, height: size.height, scale: scale) else { return nil }
        let spec = MediaRequest(width: pixels.width, height: pixels.height, version: version)
        return LoomImageRequest(cancel: page.media(name, request: spec) { media in
            guard let media else { update(nil, false); return true }
            guard let image = LoomPixelGrid(width: media.width, height: media.height, bytesPerRow: media.stride, pixels: Array(media.pixels)).image else { return false }
            update(image, false)
            return true
        })
    }
}

private extension LoomUIContext {
    func applying(_ environment: LoomApp.Environment) -> Self {
        var next = self
        if !environment.language.isEmpty { next.locale = Locale(identifier: environment.language) }
        if !environment.palette.isEmpty { next.theme.colors.merge(environment.palette.mapValues(LoomTheme.rgba)) { $1 } }
        if environment.typeScale != 1 {
            next.theme.fontSizes = theme.fontSizes.mapValues { ($0.0 * CGFloat(environment.typeScale), $0.1) }
            next.theme.nativeFonts = [:]
        }
        return next
    }

    mutating func bind(_ page: Page, document: Document, trust: LoomTrust) throws {
        guard libraries.violation(document, trust: trust) == nil else { throw PageFailure(.refused, .open) }
        let missing = document.functions.filter { libraries.isUnimplemented($0) }
        if missing.isEmpty { return }
        libraries = libraries.merged(with: LoomLibraries([]))
        for name in missing {
            if let f = libraries.function(name, kind: .async), !libraries.isImplemented(f) {
                libraries.implementAsync(name) { [weak page] args, call in
                    guard let page else { return }
                    let cancel = page.call(name, args) { result in
                        switch result {
                        case let .success(value): call.reply(value)
                        case let .failure(error): call.fail(.string(error.reason.rawValue))
                        }
                    }
                    call.onCancel(cancel)
                }
            }
            if let f = libraries.function(name, kind: .source), !libraries.isImplemented(f) {
                libraries.implementSource(name) { [weak page] args, _, publish in
                    page?.call(name, args) { result in
                        switch result {
                        case let .success(value): publish(value)
                        case let .failure(error): page?.sourceFailed(error)
                        }
                    } ?? {}
                }
            }
            if let f = libraries.function(name, kind: .action), !libraries.isImplemented(f) {
                libraries.implementAction(name) { [weak page] args, _ in page?.emit(name, args) }
            }
        }
    }
}

public extension LoomView {
    static func destination(id: DocumentID, document: Document, context: LoomUIContext, frame: CGRect, trust: LoomTrust,
                            mediaVersion: ((String) -> UInt64?)? = nil, mount: @escaping (LoomView) -> Void) -> Destination {
        Destination { page, requested, values, environment in
            guard requested == id else { throw PageFailure(.missing, .open) }
            guard values.keys.allSatisfy({ document.slot(named: $0) != nil }) else { throw PageFailure(.missing, .open) }
            var base = context
            try base.bind(page, document: document, trust: trust)
            let view = LoomView(document: document, context: base.applying(environment), initialState: values, frame: frame,
                                images: mediaVersion.map { PageImages(page, $0) }, trust: trust, startsSources: false, rendersInitially: false)
            try page.attach(view.runtime) { next in view.apply(next, context: base.applying(next)) }
            view.onEmit = { [weak page] name, args in
                if name == "needRows", args.count == 3, let list = args[0].asString, let limit = args[2].asInt,
                   args[1].isNull || args[1].asString != nil {
                    page?.needRows(list, after: args[1].asString, limit: limit)
                } else { page?.emit(name, args) }
            }
            view.apply(environment, context: nil)
            mount(view)
            view.startSources()
            view.updateNow()
        }
    }

    fileprivate func apply(_ environment: LoomApp.Environment, context: LoomUIContext?) {
        performPresentationUpdate {
            userInterfaceLayoutDirection = environment.direction == .rightToLeft ? .rightToLeft : .leftToRight
            if let context { update(context: context) }
            runtime.set(LoomDisplaySettings.motionSlot, .bool(environment.reducedMotion))
            #if !LOOM_PORTABLE
            rustPage?.reducesMotion = environment.reducedMotion
            #endif
        }
    }
}

public final class LoomApplicationPage: PageEvents {
    private var mounted: LoomView!
    public var view: LoomView { mounted }
    private var active: Page!
    public var page: Page { active }
    private var base: LoomUIContext
    public var onEvent: ((String, [LoomCore.Value]) -> Void)?
    public var onFailure: ((PageFailure) -> Void)?
    private let id: String

    public init(id: String?, document: Document, context: LoomUIContext, initialState: [String: LoomCore.Value], frame: CGRect,
                images: LoomImageSource? = nil, media: LoomNativeControlFactory? = nil, layers: LoomHostedLayerFactory? = nil,
                trust: LoomTrust, hostTextRegistry: LoomHostText? = nil) throws {
        self.id = id ?? "embedded"
        base = context
        try connect(initialState) { fields in
            LoomView(document: document, context: context, initialState: fields, frame: frame, images: images,
                     media: media, layers: layers, trust: trust, startsSources: false, rendersInitially: false, hostTextRegistry: hostTextRegistry)
        }
    }

    private func connect(_ state: [String: LoomCore.Value], _ make: @escaping ([String: LoomCore.Value]) -> LoomView) throws {
        let destination = Destination { [self] page, _, values, _ in
            let view = make(values)
            try page.attach(view.runtime) { [weak self] environment in
                guard let self else { return }
                view.apply(environment, context: self.base.applying(environment))
            }
            mounted = view
            view.onEmit = { [weak page] in page?.emit($0, $1) }
        }
        active = try Page(id, destination, state, .init(), self)
    }

    deinit { active?.close() }

    public func update(context: LoomUIContext, themeOnly: Bool = false) {
        perform {
            try page.updateHost {
                if themeOnly {
                    base.theme = context.theme
                    view.update(theme: context)
                } else {
                    base = context
                    view.update(context: context)
                    view.runtime.restoreDeferredFlush()
                }
            }
        }
    }

    public func reload(context: LoomUIContext, document: Document, bindLazyRowResources: ((LoomView) -> Void)? = nil) {
        let old = view.runtime
        view.reload(context: context, document: document, bindLazyRowResources: bindLazyRowResources)
        if view.runtime !== old || page.closed {
            base = context
            perform { try connect([:]) { [view] _ in view } }
        }
    }

    private func perform(_ body: () throws -> Void) {
        do { try body() }
        catch let error as PageFailure { onFailure?(error) }
        catch { onFailure?(PageFailure(.transport, .open)) }
    }

    public func set(_ values: [String: LoomCore.Value]) {
        perform { try page.setFields(values) }
    }

    public func action(_ page: Page, name: String, arguments: [LoomApp.Value]) { onEvent?(name, arguments.map(\.core)) }
    public func ready(_ page: Page) {}
    public func needRows(_ page: Page, list: String, after: RowID?, limit: Int) {}
    public func call(_ page: Page, request: Request, library: String, function: String, arguments: [LoomApp.Value]) {}
    public func cancel(_ page: Page, request: Request) {}
    public func mediaNeeded(_ page: Page, ticket: Ticket, source: String, request: MediaRequest) {}
    public func mediaReleased(_ page: Page, ticket: Ticket) {}
    public func failed(_ page: Page, failure: PageFailure) { onFailure?(failure) }
}

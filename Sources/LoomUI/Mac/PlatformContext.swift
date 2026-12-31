import Foundation
import LoomCore
import LoomGlassHosting

public struct LoomPlatformContext {
    private static let selectedPage = ProcessInfo.processInfo.environment["LOOM_MAC_PAGE"]
    public var directPage = Self.selectedPage
    func opensDirectly(_ document: Document, id: String) -> Bool {
        (directPage == nil || directPage == id && directPage != "off") && document.supportsDirectMacPage
    }
    public var makeNativeControl: LoomNativeControlFactory?
    public var previewNativeControl: LoomNativeControlPreview?
    public var makeGlass: LoomGlassFactory?
    public var makeGlassGroup: LoomGlassGroupFactory?
    public var textMenu: LoomTextMenuPresenter?
}

public extension LoomUIContext {
    var previewNativeControl: LoomNativeControlPreview? {
        get { platform.previewNativeControl }
        set { platform.previewNativeControl = newValue }
    }

    var makeGlass: LoomGlassFactory? {
        get { platform.makeGlass }
        set { platform.makeGlass = newValue }
    }

    var makeGlassGroup: LoomGlassGroupFactory? {
        get { platform.makeGlassGroup }
        set { platform.makeGlassGroup = newValue }
    }
}

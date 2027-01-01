import LoomCore

public protocol LoomSceneProjectedControl: LoomNativeControl {
    var projectedView: any LoomPageView { get }
}

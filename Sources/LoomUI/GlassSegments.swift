import LoomCore

public enum LoomSegmentsLens {
    public static var enabled: () -> Bool = { !LoomPlatformView.input.reducesTransparency }
}

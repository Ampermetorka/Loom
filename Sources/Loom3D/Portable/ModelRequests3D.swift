import Foundation

public enum Loom3D {
    public static var modelLoader: ((_ name: String, _ completion: @escaping (Data?) -> Void) -> Void)?
}

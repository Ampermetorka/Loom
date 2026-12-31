import CLoomBridge
import Foundation
import LoomBridge

public enum DemoCharacter3D {
    public static func payload() -> Data {
        Data((try? loom_pose_demo().bytes()) ?? [])
    }
}

import Foundation
import LoomCore

public enum DemoGLTF3D {
    public static let name = "robot.glb"

    public static func glb() -> Data { Data(LoomCompilerCall.answer(#"{"operation":"demoRobot","binary":true}"#)) }
    public static func gltf() -> Data { Data(LoomCompilerCall.answer(#"{"operation":"demoRobot"}"#)) }
}

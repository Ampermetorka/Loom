import CLoomBridge
import Foundation
import LoomBridge
import LoomModelPayload

public enum DemoCharacter3D {
    public static func payload() -> ModelPreviewPayload {
        guard let bytes = try? loom_pose_demo().bytes(),
              let payload = try? ModelPreviewPayload.decode(Data(bytes), limits: .standard) else {
            return ModelPreviewPayload(meshes: [], materials: [], textures: [])
        }
        return payload
    }
}

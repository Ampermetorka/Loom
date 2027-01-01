import Foundation
import LoomCore

public enum DemoCharacter3D {
    public static func payload() -> Data {
        Data(LoomCompilerCall.answer(#"{"operation":"demoModel"}"#))
    }
}

import CLoomBridge
import Foundation
import LoomBridge

public enum ModelPreviewPayloadError: Error, Equatable {
    case malformed
    case limitExceeded
    case empty
}

public struct ModelPreviewSummary: Equatable {
    public let clips: Int
    public let meshes: Int
    public let vertices: Int
    public let triangles: Int
    public let lower: SIMD3<Float>
    public let upper: SIMD3<Float>

    public init(_ data: Data, limits: ModelPreviewLimits) throws {
        let payload = [UInt8](data)
        let numbers = limits.words
        let answer = loom_model_summary(payload, payload.count, numbers, numbers.count)
        guard let words = try? answer.numbers(), let reason = words.first else {
            throw ModelPreviewPayloadError.malformed
        }
        guard reason == 0, words.count == 11 else {
            throw reason == 2 ? ModelPreviewPayloadError.limitExceeded : (reason == 3 ? .empty : .malformed)
        }
        clips = Int(words[1])
        meshes = Int(words[2])
        vertices = Int(words[3])
        triangles = Int(words[4])
        lower = SIMD3(Float(bitPattern: words[5]), Float(bitPattern: words[6]), Float(bitPattern: words[7]))
        upper = SIMD3(Float(bitPattern: words[8]), Float(bitPattern: words[9]), Float(bitPattern: words[10]))
    }
}

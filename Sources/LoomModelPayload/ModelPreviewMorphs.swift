extension ModelPreviewPayload {
    public static let maxMorphWeight: Float = 1000
    public static let maxMorphTargets = 64

    public struct MorphTarget: Equatable {
        public var positions: [Float]
        public var normals: [Float]

        public init(positions: [Float] = [], normals: [Float] = []) {
            self.positions = positions
            self.normals = normals
        }
    }

    public struct MorphTrack: Equatable {
        public var meshIndex: UInt32
        public var times: [Float]
        public var weights: [Float]

        public init(meshIndex: UInt32, times: [Float], weights: [Float]) {
            self.meshIndex = meshIndex
            self.times = times
            self.weights = weights
        }
    }

    public struct MorphClip: Equatable {
        public var name: String
        public var duration: Float
        public var tracks: [MorphTrack]

        public init(name: String, duration: Float, tracks: [MorphTrack]) {
            self.name = name
            self.duration = duration
            self.tracks = tracks
        }
    }

    var hasMorphs: Bool { meshes.contains { !$0.morphTargets.isEmpty } }

    static func write(_ targets: [MorphTarget], weights: [Float], to writer: inout ModelPreviewWriter) {
        writer.u32(UInt32(targets.count))
        writer.floats(weights)
        for target in targets {
            writer.u32((target.positions.isEmpty ? 0 : 1) | (target.normals.isEmpty ? 0 : 2))
            writer.floats(target.positions)
            writer.floats(target.normals)
        }
    }

    static func write(_ clips: [MorphClip], to writer: inout ModelPreviewWriter) {
        writer.u32(UInt32(clips.count))
        for clip in clips {
            writer.string(clip.name)
            writer.floats([clip.duration])
            writer.u32(UInt32(clip.tracks.count))
            for track in clip.tracks {
                writer.u32(track.meshIndex)
                writer.u32(UInt32(track.times.count))
                writer.floats(track.times)
                writer.floats(track.weights)
            }
        }
    }
}

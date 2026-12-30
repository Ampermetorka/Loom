import CLoomBridge
import LoomBridge
import LoomSIMD

public final class ModelMorph3D {
    private let model: LoomBridgeObject
    private let mesh: Int
    let weightCount: Int

    init(model: LoomBridgeObject, mesh: Int, weightCount: Int) {
        self.model = model
        self.mesh = mesh
        self.weightCount = weightCount
    }

    @discardableResult
    public func apply(_ input: some Collection<Float>, to base: [ModelVertex3D], into out: inout [ModelVertex3D]) -> Bool {
        let weights = Array(input)
        func deform(_ output: inout [ModelVertex3D]) -> Bool {
            model.use { loom_morph_apply($0, mesh, weights, weights.count, base, &output, base.count) == LOOM_BRIDGE_DONE }
        }
        if out.count == base.count { return deform(&out) }
        var fresh = base
        guard deform(&fresh) else { return false }
        out = fresh
        return true
    }
}

final class MorphedMesh3D {
    let rasterAsset = RasterAsset3D()
    private(set) var vertices: [ModelVertex3D] = []
    private var weights: [Float] = []
    var upload: ModelUpload3D?

    func update(_ morph: ModelMorph3D, _ weights: ArraySlice<Float>, base: [ModelVertex3D]) {
        guard !self.weights.elementsEqual(weights) else { return }
        rasterAsset.clear()
        self.weights = Array(weights)
        morph.apply(self.weights, to: base, into: &vertices)
        upload = nil
    }
}

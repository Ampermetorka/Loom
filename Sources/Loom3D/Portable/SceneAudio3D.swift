import LoomCore
import LoomSIMD
import LoomUI

extension LoomAudioListener {
    init(eye: F3, target: F3) {
        let way = target - eye
        let length = simd_length(way)
        let forward = length > 1e-5 ? way / length : F3(0, 0, -1)
        self.init(position: eye, forward: forward, up: abs(forward.y) > 0.999 ? F3(0, 0, -1) : F3(0, 1, 0))
    }
}

protocol SceneSpatialSource3D: LoomSpatialAudioSource {
    var core: SceneRuntime3D { get }
}

extension SceneSpatialSource3D {
    public var spatialIs3D: Bool { true }

    public var spatialPaused: Bool {
        if let container = core.container, case let .record(r) = container.style.scene3d, let p = r["paused"] {
            return p.isTruthy
        }
        return core.config.paused
    }

    public func spatialContains(_ element: Element) -> Bool { core.scene.existing(element) != nil }

    public func spatialPosition(of element: Element) -> SIMD3<Float>? { core.scene.existing(element)?.worldPosition }
}

public final class SceneListener3D: SceneSpatialSource3D {
    let core = SceneRuntime3D()
    private var looked: (eye: F3, target: F3)?
    private var needsUpdate = false

    public init(trust: LoomTrust, models: LoomModelAssetSource?, modelsArrived: @escaping () -> Void) {
        core.configure(trust: trust, allowsPhysics: trust == .app || models == nil)
        if let models {
            core.scene.modelResolver = { ModelLibrary.asset(named: $0, from: models, trust: $1) }
        } else {
            let requests = ModelRequests3D { [weak self] in
                guard let self, core.scene.refreshPendingModels() else { return }
                needsUpdate = true
                modelsArrived()
            }
            core.scene.modelResolver = { requests.asset(named: $0, trust: $1) }
        }
    }

    public static func container(in root: Element, keeping last: Element?) -> Element? {
        SceneRuntime3D.containers(in: root, keeping: last, limit: 1).first
    }

    public func hear(_ scene: Element) {
        let trust = core.scene.trust
        func timing(_ physics: ScenePhysics) { core.configureTiming(physics, trust: trust, fixedTicking: false) { _, _ in } }
        let step = core.sync(scene, configure: { self.core.applyConfig($0, trust: trust, applyTiming: timing) },
                             syncPhysics: { self.core.syncPhysics(trust: trust, fixedTicking: false, applyTiming: timing) })
        if step.synced { needsUpdate = true }
        update()
        let frame = core.project(after: 0, drawing: true, shadowsEnabled: false)
        looked = (frame.eye, frame.target)
    }

    public func perform(_ name: String, _ args: [Value]) {
        if core.perform(name, args, beforeSculpt: update, beforeModel: update).pending { needsUpdate = true }
    }

    private func update() {
        guard needsUpdate else { return }
        core.scene.update()
        needsUpdate = false
    }

    public func spatialListener() -> LoomAudioListener? { looked.map { LoomAudioListener(eye: $0.eye, target: $0.target) } }
}

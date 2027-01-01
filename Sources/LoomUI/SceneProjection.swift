import LoomCore

extension LoomView {
    func projectIntoScene(_ projected: LoomSceneProjectedControl, frame: CGRect, in content: CALayer?) {
        guard let content else { return unprojectFromScene(projected) }
        let id = ObjectIdentifier(projected.projectedView), plane = sceneProjections[id] ?? Self.projectionPlane()
        sceneProjections[id] = plane
        LoomLayerTransaction.still {
            if plane.superlayer !== content { content.addSublayer(plane) }
            if plane.frame != frame { plane.frame = frame }
        }
        Self.mount(projected.projectedView, in: plane)
    }

    func unprojectFromScene(_ control: AnyObject) {
        guard let projected = control as? LoomSceneProjectedControl,
              let plane = sceneProjections.removeValue(forKey: ObjectIdentifier(projected.projectedView)) else { return }
        Self.mount(projected.projectedView, in: nil)
        plane.removeFromSuperlayer()
    }

    func scenePlane(of control: LoomNativeControl) -> CALayer? {
        (control as? LoomSceneProjectedControl).flatMap { sceneProjections[ObjectIdentifier($0.projectedView)] }
    }

    func sceneProjection(of view: any LoomPageView) -> CALayer? { sceneProjections[ObjectIdentifier(view)] }

    private static func mount(_ view: any LoomPageView, in plane: CALayer?) {
        if let direct = view as? LoomMacPageView { direct.mountRenderedLayers(in: plane) }
        else { (view as? LoomView)?.mountRenderedLayers(in: plane) }
    }

    private static func projectionPlane() -> CALayer {
        let plane = CALayer()
        plane.anchorPoint = .zero; plane.actions = ["bounds": NSNull(), "position": NSNull(), "sublayers": NSNull(), "onOrderIn": NSNull(), "onOrderOut": NSNull()]
        return plane
    }
}

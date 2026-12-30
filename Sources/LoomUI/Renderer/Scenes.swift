import CLoomHost
import Foundation
import Loom3D
import LoomCore
import LoomUI

final class Scenes {
    unowned let screen: Screen
    private var cancelFrames: (() -> Void)?
    private var listener: SceneDriver3D?
    private weak var listened: Element?
    private weak var pressed: Element?
    private var isHeld = false
    private var pointer: CGPoint?
    private let hovers: Bool

    init(_ screen: Screen) {
        self.screen = screen
        hovers = screen.document.handlers.contains { $0.name == "hover3d" }
    }

    deinit { cancelFrames?() }

    func install(in libraries: LoomLibraries) -> LoomLibraries {
        let names = screen.document.functions.filter { $0.hasPrefix("g3d.") && libraries.function($0, kind: .action) != nil }
        guard !names.isEmpty else { return libraries }
        let result = LoomLibraries().merged(with: libraries), isHeard = screen.document.uses(.sound)
        for name in names {
            result.implementAction(name) { [weak self] args, _ in
                guard let self else { return }
                if isHeard { _ = heard?.perform(name, args) }
                screen.asksForFrame()
            }
        }
        return result
    }

    var models: LoomModelAssetSource? {
        #if os(macOS)
        screen.models
        #else
        screen.hostingView?.models ?? screen.models
        #endif
    }

    var heard: SceneDriver3D? {
        guard let scene = SceneDriver3D.containers(in: screen.runtime.root, keeping: listened, limit: 1).first else {
            (listener, listened) = (nil, nil)
            return nil
        }
        if listener == nil || listened !== scene {
            (listener, listened) = (SceneDriver3D(trust: screen.runtime.trust, models: models), scene)
            listener?.modelsArrived = { requestHostFrame(202) }
        }
        listener?.sync(scene)
        listener?.look()
        return listener
    }

    private var shown: [Element] {
        var found: [Element] = []
        screen.runtime.root.forEachInSubtree { if $0.kind == .scene3D { found.append($0) } }
        return found
    }

    func finish(moving: Bool) {
        if !moving || shown.isEmpty {
            cancelFrames?()
            cancelFrames = nil
        } else if cancelFrames == nil {
            cancelFrames = screen.loomFrames(maxFps: 60) { [weak screen] _ in
                if let screen, !screen.drawing { _ = screen.hostedPage?.advanceSlots(at: screen.clock.advanced) }
            }
        }
        updateHover()
    }

    private func letsThrough(_ element: Element) -> Bool {
        guard let panel = sequence(first: element, next: \.parent).first(where: { $0.style.panel3d != .null }), case let .record(fields) = panel.style.node3d else { return false }
        return fields["hoverable"]?.isTruthy == false
    }

    private func target(at point: CGPoint) -> Element? {
        let top = screen.hit(point) { $0.kind == .scene3D || (Screen.interactive($0) || $0.style.physics != .null) && !letsThrough($0) }?.element
        return top?.kind == .scene3D ? top : nil
    }

    private func tell(_ phase: Int, _ point: CGPoint, to scene: Element) -> Bool {
        screen.hostedPage?.physicsPointer(phase, point, scene: scene) == true
    }

    func press(at point: CGPoint) -> Bool {
        isHeld = true
        pressed = target(at: point)
        return pressed.map { tell(0, point, to: $0) } == true
    }

    func drag(to point: CGPoint) {
        pointer = point
        if let pressed, tell(1, point, to: pressed) { requestHostFrame(204) }
    }

    func release(at point: CGPoint) { endPress(at: point) }

    func cancelPress() { if isHeld { endPress(at: nil) } }

    private func endPress(at point: CGPoint?) {
        isHeld = false
        if let scene = pressed {
            pressed = nil
            _ = tell(point == nil ? 8 : 2, point ?? .zero, to: scene)
        }
        if updateHover() { requestHostFrame(207) }
    }

    func hover(_ point: CGPoint?) -> Bool {
        let entered = pointer == nil && point != nil && hovers
        pointer = point
        return updateHover() || entered
    }

    @discardableResult
    private func updateHover() -> Bool {
        guard hovers, !isHeld else { return false }
        let over = pointer.flatMap(target)
        var changed = false
        for scene in shown where scene !== over && tell(3, CGPoint(x: -1, y: -1), to: scene) { changed = true }
        if let over, let pointer, tell(3, pointer, to: over) { changed = true }
        return changed
    }
}

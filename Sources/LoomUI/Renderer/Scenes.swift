import CLoomHost
import Foundation
import LoomCore
import LoomUI

final class Scenes {
    unowned let screen: Screen
    private var cancelFrames: (() -> Void)?
    private let hovers: Bool
    private var isHeld = false
    private static let outside = CGPoint(x: -1e9, y: -1e9)
    private var pointer: CGPoint?

    init(_ screen: Screen) {
        self.screen = screen
        hovers = screen.document.handlers.contains { $0.name == "hover3d" }
    }

    deinit { cancelFrames?() }

    func install(in libraries: LoomLibraries) -> LoomLibraries {
        let names = screen.document.functions.filter { $0.hasPrefix("g3d.") && libraries.function($0, kind: .action) != nil }
        guard !names.isEmpty else { return libraries }
        let result = LoomLibraries().merged(with: libraries)
        for name in names { result.implementAction(name) { [weak self] _, _ in self?.screen.asksForFrame() } }
        return result
    }

    var models: LoomModelAssetSource? {
        #if os(macOS)
        screen.models
        #else
        screen.hostingView?.models ?? screen.models
        #endif
    }

    func finish(moving: Bool) {
        if !moving {
            cancelFrames?()
            cancelFrames = nil
        } else if cancelFrames == nil {
            cancelFrames = screen.loomFrames(maxFps: 60) { [weak screen] _ in
                if let screen, !screen.drawing { _ = screen.hostedPage?.advanceSlots(at: screen.clock.advanced) }
            }
        }
        if !isHeld, let pointer, screen.hostedPage?.physicsPointer(3, pointer) == true { requestHostFrame(207) }
    }

    func press(at point: CGPoint) -> Bool {
        isHeld = true
        return screen.hostedPage?.physicsPointer(0, point) == true
    }

    func drag(to point: CGPoint) {
        guard isHeld, screen.hostedPage?.physicsPointer(1, point) == true else { return }
        screen.endDrag()
        requestHostFrame(204)
    }

    func release(at point: CGPoint) {
        guard isHeld else { return }
        isHeld = false
        if screen.hostedPage?.physicsPointer(2, point) == true { requestHostFrame(207) }
    }

    func cancelPress() {
        guard isHeld else { return }
        isHeld = false
        if screen.hostedPage?.physicsPointer(8, .zero) == true { requestHostFrame(207) }
    }

    func hover(_ point: CGPoint?) -> Bool {
        guard hovers else { return false }
        let entered = (pointer == nil || pointer == Self.outside) && point != nil
        let sample = point ?? Self.outside
        pointer = sample
        return screen.hostedPage?.physicsPointer(3, sample) == true || entered
    }
}

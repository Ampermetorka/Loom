@_spi(PixelProof) @testable import LoomRenderer
import LoomCompiler
@testable import LoomCore
import XCTest

class PaintStage {
    let screen: Screen
    let session: LoomLayoutSession
    let painter: Painter
    var size: CGSize
    var time = 0.0
    var paper: Ink?
    var before: ((Double) -> Void)?
    private var transitionOwners: [ObjectIdentifier: Int] = [:]

    func trackTransitions(_ elements: [Element]) {
        for handle in screen.hostedPage?.handles(elements) ?? [] {
            transitionOwners[ObjectIdentifier(handle.element)] = handle.id
        }
    }

    func transitionID(_ element: Element) -> Int? {
        transitionOwners[ObjectIdentifier(element)]
    }

    func lifts(_ id: Int, child: Int) -> Bool? {
        guard var answer = screen.hostedPage?.observe([.string("transitionState"), .int(id), .int(child)]),
              let held = answer.byte() else { return nil }
        return held != 0
    }

    func transition(_ element: Element, over own: Double = 0) -> (opacity: Double, blur: Double)? {
        guard let id = transitionOwners[ObjectIdentifier(element)],
              var answer = screen.hostedPage?.observe([.string("transitionState"), .int(id), .double(own)]),
              let opacity = answer.double(), let blur = answer.double() else { return nil }
        return (opacity, blur)
    }

    var hasTransitions: Bool? { screen.hostedPage.map { $0.observe([.string("transitioning")])?.firstFlag == true } }

    var leavingCount: Int? {
        guard var answer = screen.hostedPage?.observe([.string("transitionState")]), answer.byte() != nil else { return nil }
        return answer.count()
    }

    func leavingOpacity(_ element: Element, name: String) -> (local: Double, group: Double, composed: Double)? {
        guard let id = transitionOwners[ObjectIdentifier(element)],
              var answer = screen.hostedPage?.observe([.string("transitionState"), .int(id), .string(name)]),
              let local = answer.double(), let group = answer.double(), let composed = answer.double() else { return nil }
        return (local, group, composed)
    }

    func leavingPicture(_ element: Element, name: String) -> Drawn? {
        guard let id = transitionOwners[ObjectIdentifier(element)],
              var answer = screen.hostedPage?.observe([.string("transitionState"), .int(id), .double(0)]),
              answer.double() != nil, answer.double() != nil, let opacity = answer.double(),
              let rect = answer.rect() else { return nil }
        return Drawn(name: name, alpha: opacity, rect: rect)
    }

    init(_ source: String, _ size: CGSize = CGSize(width: 200, height: 160), theme: String = "Day", paper: Ink? = nil, media: URL? = nil, trust: LoomTrust? = nil, follows: Bool = false, visibleRowsOnly: Bool? = nil) throws {
        let images = try Images(icons: nil, media: media), palette = try Palette(file: nil, name: theme)
        let document = try trust.map { try LoomCompiler.compile(source, trust: $0) } ?? LoomCompiler.compile(source)
        screen = try Screen(document: document, title: "", size: size, state: [:], palette: palette, images: images, trust: trust ?? .app)
        screen.clock.useRecordedTime()
        session = screen.session
        painter = screen.painter
        if let trust { painter.trusted = trust == .app }
        (self.size, self.paper) = (size, paper)
        if paper == nil { painter.isActive = { true } }
        session.hostRules.buildsRowsAheadLater = visibleRowsOnly ?? follows
    }

    func set(_ slot: String, _ value: Value) { session.runtime.set(slot, value) }

    @discardableResult
    func frame(_ time: Double, _ changes: [String: Value] = [:]) -> Double? {
        for (name, value) in changes { session.runtime.set(name, value) }
        before?(time)
        screen.background = paper ?? painter.palette.ink(.token("background"), "background")
        screen.frame(size, scale: Double(painter.scale), time: time)
        return screen.hostedPage?.nextWake(includingParts: true)
    }

    @discardableResult
    func draw(after seconds: Double = 1.0 / 60, _ changes: [String: Value] = [:]) -> Double? {
        time += seconds
        return frame(time, changes)
    }

    func find(_ id: String) -> Element? {
        func find(_ e: Element) -> Element? { e.style.id == id ? e : e.children.lazy.compactMap(find).first }
        return find(session.runtime.root)
    }

    func shot(_ times: Double...) throws -> Data {
        var times = times.isEmpty ? [0] : times
        return try paintedData(size) { _ in
            times.forEach { self.frame($0) }
            times.removeFirst(times.count - 1)
        }
    }
}

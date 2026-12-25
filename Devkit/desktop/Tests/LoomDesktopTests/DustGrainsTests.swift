import LoomCore
@testable import LoomRenderer
import XCTest

final class DustGrainsTests: XCTestCase {
    private func shown(_ grains: inout DustGrains, at time: Double, seed: Int, births: Double) -> [Int] {
        let last = Int((time * births).rounded(.down)), first = Int(((time - 1) * births).rounded(.down)) + 1
        var numbers: [Int] = [], isSame = true
        grains.flow(first...last, seed: seed, births: births).forEach(first...last) { number, grain in
            numbers.append(number)
            isSame = isSame && grain == DustGrains.Grain(seed, number)
        }
        XCTAssertEqual(numbers, Array(first...last))
        XCTAssertTrue(isSame, "\(seed) \(births) \(time)")
        return numbers
    }

    func testKeptGrainsAreTheOnesTheTimeAsksFor() {
        var grains = DustGrains()
        for time in [0, 0.008, 0.5, 1.51, 1.5, 1.5, 2.4, 2.1, 9, 86_400.2, 86_400.21, 3] {
            grains.beginFrame()
            for births in [1.2, 41.7, 2000] {
                for seed in 1...3 { XCTAssertFalse(shown(&grains, at: time, seed: seed, births: births).isEmpty) }
            }
            XCTAssertFalse(shown(&grains, at: time + 0.4, seed: 1, births: 41.7).isEmpty)
        }
    }

    func testAGrainIsMadeOfItsSeedAndNumber() {
        var random = LoomParticleRandom(stream: 2, number: 77)
        let numbers = (0..<5).map { _ in random.unit() }, grain = DustGrains.Grain(2, 77)
        XCTAssertEqual([grain.x, grain.y], [numbers[0], numbers[1]])
        XCTAssertEqual([grain.cos, grain.sin], [cos(numbers[2] * 2 * .pi), sin(numbers[2] * 2 * .pi)])
        XCTAssertEqual([grain.speed, grain.light], [(numbers[3] * 2 - 1) * 10, numbers[4] + 0.5])
    }

    func testGrainsThatAFrameLeavesOutAreDropped() {
        var grains = DustGrains()
        for births in [30.5, 60.5] { _ = shown(&grains, at: 4, seed: 1, births: births) }
        grains.beginFrame()
        _ = shown(&grains, at: 4.1, seed: 1, births: 60.5)
        XCTAssertEqual(grains.flows.keys.map(\.births), [60.5])
        XCTAssertEqual(grains.previous.keys.map(\.births), [30.5])
        grains.beginFrame()
        XCTAssertEqual(grains.previous.keys.map(\.births), [60.5])
        grains.beginFrame()
        XCTAssertTrue(grains.flows.isEmpty && grains.previous.isEmpty)
    }
}

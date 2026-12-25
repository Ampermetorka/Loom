import Foundation
import LoomCore

struct DustGrains {
    struct Grain: Equatable {
        let x: Double, y: Double
        let cos: Double, sin: Double
        let speed: Double, light: Double

        init(_ seed: Int, _ number: Int) {
            var random = LoomParticleRandom(stream: seed, number: number)
            (x, y) = (random.unit(), random.unit())
            let angle = random.unit() * 2 * .pi
            (cos, sin) = (Foundation.cos(angle), Foundation.sin(angle))
            speed = random.spread() * Dust.reach
            light = random.unit() + 0.5
        }
    }

    struct Source: Hashable {
        let seed: Int
        let births: Double
    }

    struct Flow {
        private let seed: Int, start: Int
        private var grains: [Grain]
        private var end: Int

        fileprivate init(_ numbers: ClosedRange<Int>, seed: Int, births: Double) {
            self.seed = seed
            start = numbers.lowerBound
            end = start + max(numbers.count, Int(births.rounded(.up)))
            grains = (start..<end).map { Grain(seed, $0) }
        }

        fileprivate func reaches(_ numbers: ClosedRange<Int>) -> Bool {
            numbers.lowerBound < end && numbers.lowerBound >= max(end, numbers.upperBound + 1) - grains.count
        }

        fileprivate mutating func move(to last: Int) {
            for number in end..<max(end, last + 1) { grains[slot(number)] = Grain(seed, number) }
            end = max(end, last + 1)
        }

        private func slot(_ number: Int) -> Int { (number - start) % grains.count }

        func forEach(_ numbers: ClosedRange<Int>, _ body: (Int, Grain) -> Void) {
            var slot = slot(numbers.lowerBound)
            for number in numbers {
                body(number, grains[slot])
                slot = slot + 1 == grains.count ? 0 : slot + 1
            }
        }
    }

    private(set) var flows: [Source: Flow] = [:], previous: [Source: Flow] = [:]

    mutating func beginFrame() {
        previous = flows
        flows = [:]
    }

    mutating func flow(_ numbers: ClosedRange<Int>, seed: Int, births: Double) -> Flow {
        let source = Source(seed: seed, births: births)
        let known = flows.removeValue(forKey: source) ?? previous.removeValue(forKey: source)
        var flow = known.flatMap { $0.reaches(numbers) ? $0 : nil } ?? Flow(numbers, seed: seed, births: births)
        flow.move(to: numbers.upperBound)
        flows[source] = flow
        return flow
    }
}

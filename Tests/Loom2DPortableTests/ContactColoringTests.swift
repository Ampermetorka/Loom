import XCTest
@testable import LoomWorkers

final class ContactColoringTests: XCTestCase {
    private func color(_ contacts: [(a: Int, b: Int, points: Int)], bodies: Int, fixed: Set<Int> = []) -> ContactColoring {
        var coloring = ContactColoring(mostPoints: 2)
        coloring.begin(bodies: bodies)
        let keys = contacts.map { contact in
            coloring.count(coloring.pick(contact.a, contact.b, dynamicA: !fixed.contains(contact.a), dynamicB: !fixed.contains(contact.b)), points: contact.points)
        }
        let total = coloring.layOut()
        for (i, key) in keys.enumerated() { coloring.place(Int32(i), key) }
        XCTAssertEqual(total.bundles * 4, coloring.slots.count)
        let points = (0..<total.bundles).map { coloring.span($0).count }
        XCTAssertEqual(total.points, points.reduce(0, +))
        return coloring
    }

    func testContactsOfOneColorMoveDifferentBodies() {
        var contacts: [(a: Int, b: Int, points: Int)] = []
        for k in 0..<400 {
            let a = k % 60, b = (k * 7 + k / 60 + 1) % 61
            if a != b { contacts.append((a, b, 1 + k % 2)) }
        }
        let coloring = color(contacts, bodies: 61, fixed: [60])
        var placed = 0
        for one in 0...ContactColoring.overflow {
            var moved: Set<Int> = []
            for bundle in coloring.bundles(of: one) {
                let row = coloring.slots[bundle * 4..<bundle * 4 + 4]
                let own = row.filter { $0 >= 0 }.map { contacts[Int($0)] }
                let points = coloring.span(bundle).count
                placed += own.count
                XCTAssertTrue(own.allSatisfy { $0.points == points })
                if one == ContactColoring.overflow { XCTAssertEqual(own.count, 1); continue }
                for body in own.flatMap({ [$0.a, $0.b] }) where body != 60 { XCTAssertTrue(moved.insert(body).inserted) }
            }
        }
        XCTAssertEqual(placed, contacts.count)
    }

    func testABodyWithTooManyContactsUsesTheOverflow() {
        let coloring = color((1...30).map { (a: 0, b: $0, points: 1) }, bodies: 31)
        XCTAssertEqual(coloring.bundles(of: ContactColoring.overflow).count, 10)
        let resting = color((1...30).map { (a: 0, b: $0, points: 1) }, bodies: 31, fixed: Set(1...30))
        XCTAssertEqual(resting.bundles(of: ContactColoring.overflow).count, 7)
        XCTAssertTrue(resting.bundles(of: 0).isEmpty)
    }

    func testIslandsShareTheirLowestBody() {
        var islands = BodyIslands()
        islands.resize(6)
        for body in 0..<Int32(6) { islands[body] = body }
        islands.join(4, 5)
        islands.join(2, 3)
        islands.join(3, 5)
        XCTAssertEqual((0..<Int32(6)).map { islands.root(of: $0) }, [0, 1, 2, 2, 2, 2])
        XCTAssertEqual(islands[5], 2)
    }
}

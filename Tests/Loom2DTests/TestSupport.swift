import Loom2D
import XCTest

class Loom2DTestCase: XCTestCase {
    override func setUp() {
        super.setUp()
        Loom2D.install()
    }
}

func galleryPage(_ id: String) throws -> String {
    try String(contentsOfFile: #filePath.replacingOccurrences(of: "Loom2DTests/TestSupport.swift", with: "Fixtures/gallery/\(id)/page.loom"), encoding: .utf8)
}

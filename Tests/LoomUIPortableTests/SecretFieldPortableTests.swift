import Foundation
import LoomCompiler
@testable import LoomCore
@_spi(LoomDesktop) @testable import LoomUI
import XCTest

final class SecretFieldPortableTests: XCTestCase {
    private final class TextHost: LoomSecretTextHost {
        var stringValue = ""
        var frame = CGRect.zero
        var bounds: CGRect { frame }
        var isHidden = false
        var childHosts: [LoomHost] { [] }
        func removeFromSuperview() {}
    }

    func testAHostTextFieldSubmitsWhatItShows() {
        let host = TextHost()
        var submitted: [String] = []
        let input = LoomFieldSecretInput(field: host) { submitted.append($0) }
        input.setSecretText("pa55")
        XCTAssertEqual(host.stringValue, "pa55")
        host.stringValue += "!"
        XCTAssertEqual(input.secretText, "pa55!")
        input.submitSecretText()
        XCTAssertEqual(submitted, ["pa55!"])
    }

    func testANewSecretReachesOnlyTheTextsThatShowIt() throws {
        let runtime = LoomTestPage(document: try LoomCompiler.compile("""
        VStack {
            Text("").secretText("word").id("first")
            HStack {
                Text("word").id("plain")
                Text("").secretText("word", format: "2. %@").id("second")
            }
            Text("").secretText("words").id("other")
            TextField("Word").secretField("word").id("field")
        }
        """), trust: .app)
        var ids: [String] = [], reshaped: [String] = []
        runtime.root.forEachDescendant {
            $0.textStamp = $0.styleStamp
            ids.append($0.style.id)
        }
        XCTAssertEqual(ids.filter { !$0.isEmpty }, ["first", "plain", "second", "other", "field"])
        XCTAssertTrue(LoomSecretText.change("word", in: runtime.root, stored: true) { reshaped.append($0.style.id) })
        XCTAssertEqual(reshaped, ["first", "second"])
        runtime.root.forEachDescendant { XCTAssertEqual($0.textStamp != $0.styleStamp, reshaped.contains($0.style.id), $0.style.id) }
    }

}

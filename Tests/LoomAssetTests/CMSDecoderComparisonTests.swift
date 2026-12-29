import Foundation
import LoomCMSVerifierServer
import Security
import XCTest

private struct CMSFixtures: Decodable {
    struct Message: Decodable {
        let certificate: String
        let message: Data
        let valid: Bool
    }

    let digest: Data
    let certificates: [String: Data]
    let messages: [String: Message]

    static func load() throws -> CMSFixtures {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("Fixtures/cms-signatures.json")
        return try JSONDecoder().decode(CMSFixtures.self, from: Data(contentsOf: url))
    }

    static func mutate(_ bytes: [UInt8], seed: inout UInt64) -> [UInt8] {
        func next(_ bound: Int) -> Int {
            seed ^= seed << 13
            seed ^= seed >> 7
            seed ^= seed << 17
            return Int(truncatingIfNeeded: seed >> 33) % bound
        }
        var result = bytes
        switch next(4) {
        case 0: result[next(result.count)] ^= 1 << UInt8(next(8))
        case 1: result.insert(UInt8(next(256)), at: next(result.count))
        case 2: result.remove(at: next(result.count))
        default: result = Array(result.prefix(next(result.count)))
        }
        return result
    }
}

final class CMSDecoderComparisonTests: XCTestCase {
    private func systemAccepts(_ signature: Data, digest: Data, certificate: Data) -> Bool {
        var decoder: CMSDecoder?
        guard CMSDecoderCreate(&decoder) == errSecSuccess, let decoder,
              CMSDecoderUpdateMessage(decoder, Array(signature), signature.count) == errSecSuccess,
              CMSDecoderFinalizeMessage(decoder) == errSecSuccess else { return false }
        var count = 0
        var content: CFData?
        var signer: SecCertificate?
        var trust: SecTrust?
        var status = CMSSignerStatus.unsigned
        return CMSDecoderGetNumSigners(decoder, &count) == errSecSuccess && count == 1 &&
            CMSDecoderCopyContent(decoder, &content) == errSecSuccess && (content as Data?) == digest &&
            CMSDecoderCopySignerStatus(decoder, 0, SecPolicyCreateBasicX509(), false, &status, &trust, nil) == errSecSuccess &&
            status == .valid &&
            CMSDecoderCopySignerCert(decoder, 0, &signer) == errSecSuccess &&
            signer.map { SecCertificateCopyData($0) as Data } == certificate
    }

    func testMessagesGetTheAnswerOfTheSystemDecoder() throws {
        let fixtures = try CMSFixtures.load()
        let stricter: Set = ["same-name-other-key", "bits-1023", "short-signature", "nested-chunks", "constructed-keyid", "unknown-content-plain", "sha1", "sha384", "deep-attribute"]
        for (name, fixture) in fixtures.messages {
            let certificate = try XCTUnwrap(fixtures.certificates[fixture.certificate])
            XCTAssertEqual(LoomCMSVerifier.verifySignature(fixture.message, digest: fixtures.digest, certificate: certificate), fixture.valid, name)
            guard !stricter.contains(name) else { continue }
            XCTAssertEqual(systemAccepts(fixture.message, digest: fixtures.digest, certificate: certificate), fixture.valid, name)
        }
    }

    func testDamagedMessagesAreNeverAcceptedAgainstTheSystemDecoder() throws {
        let fixtures = try CMSFixtures.load()
        var seed: UInt64 = 0x2545_f491_4f6c_dd1d
        for (name, fixture) in fixtures.messages.sorted(by: { $0.key < $1.key }) where fixture.valid && !name.hasPrefix("good-extra") {
            let certificate = try XCTUnwrap(fixtures.certificates[fixture.certificate])
            for _ in 0..<30 {
                let damaged = Data(CMSFixtures.mutate([UInt8](fixture.message), seed: &seed))
                guard LoomCMSSignature.verify(damaged, digest: fixtures.digest, certificate: certificate) else { continue }
                XCTAssertTrue(systemAccepts(damaged, digest: fixtures.digest, certificate: certificate), "\(name) \(damaged.base64EncodedString())")
            }
        }
    }
}

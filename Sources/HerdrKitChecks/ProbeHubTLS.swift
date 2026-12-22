import Foundation
import Security
@testable import HerdrKit

/// Temporary: finds out why `SecPKCS12Import` sometimes answers success with no identity. Prints, never fails.
/// Every key here is made for this loop and deleted with its folder.
func probeHubTLS() {
    let root = URL(fileURLWithPath: NSTemporaryDirectory() + "hkprobe-\(UUID().uuidString)")
    defer { try? FileManager.default.removeItem(at: root) }
    var failed = 0, short = 0, shortFailed = 0
    let start = Date()
    var n = 0
    while n < 1500, Date().timeIntervalSince(start) < 150 {
        n += 1
        let dir = root.appendingPathComponent("\(n)")
        defer { try? FileManager.default.removeItem(at: dir) }
        var failure: String?
        do { _ = try HubTLS.selfSigned(in: dir, names: ["127.0.0.1"]) } catch { failure = "\(error)" }
        let scalar = scalarBytes(dir.appendingPathComponent("key.pem"))
        let isShort = scalar.count != 32 || scalar.first == 0
        if isShort { short += 1; if failure != nil { shortFailed += 1 } }
        guard failure != nil || isShort else { continue }
        if failure != nil { failed += 1 }
        var again: [String] = []
        if failure != nil, let data = try? Data(contentsOf: dir.appendingPathComponent("identity.p12")) {
            for _ in 0..<3 {
                Thread.sleep(forTimeInterval: 0.2)
                var items: CFArray?
                let opts: [String: Any] = [kSecImportExportPassphrase as String: HubTLS.p12Password, kSecImportToMemoryOnly as String: true]
                let status = SecPKCS12Import(data as CFData, opts as CFDictionary, &items)
                again.append("\(status) \((items as? [[String: Any]])?.map { $0.keys.sorted() } ?? [])")
            }
        }
        print("PROBE \(n) after \(Int(Date().timeIntervalSince(start))) s: \(failure ?? "ok"), private key \(scalar.count) bytes, first \(scalar.first.map { "\($0)" } ?? "?"), again \(again)")
    }
    print("PROBE done: \(n) certificates, \(failed) failed; \(short) short keys, \(shortFailed) of them failed")
}

/// The private number of a PKCS#8 or SEC1 P-256 key: the octet string after `INTEGER 1` in ECPrivateKey.
private func scalarBytes(_ pem: URL) -> [UInt8] {
    guard let text = try? String(contentsOf: pem, encoding: .utf8) else { return [] }
    let body = text.split(separator: "\n").drop { !($0.hasPrefix("-----BEGIN") && $0.contains("PRIVATE KEY")) }
        .dropFirst().prefix { !$0.hasPrefix("-----") }.joined()
    guard let der = Data(base64Encoded: body).map({ [UInt8]($0) }), der.count > 40 else { return [] }
    for i in 0..<(der.count - 5) where der[i] == 2 && der[i + 1] == 1 && der[i + 2] == 1 && der[i + 3] == 4 {
        let len = Int(der[i + 4])
        return Array(der[(i + 5)...].prefix(len))
    }
    return []
}

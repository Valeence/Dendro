import CryptoKit
import Foundation

/// What the PC asks for.
struct Request {
    let words: [String]
    var sharp: Bool { words[0] == "sharp" }
    var control: Bool { words[1] == "control" }
    /// 0 for the main one.
    let display: UInt32

    init(_ words: [String]) throws {
        guard words.count == 3, ["smooth", "sharp"].contains(words[0]),
            ["view", "control"].contains(words[1]),
            let display = UInt32(words[2]), String(display) == words[2]
        else { throw Fault.failed }
        self.words = words
        self.display = display
    }

    func message(_ challenge: Data) -> Data {
        Data("Dendro Remote screen 1\n\(words.joined(separator: " "))\n".utf8) + challenge
    }

    /// The proof is the public key of the PC followed by its signature. The key has to be one that
    /// the user has let in, with the same limits.
    func accepts(_ proof: Data, challenge: Data, allowed: Data) -> Bool {
        let key = proof.prefix(32)
        guard proof.count == 96,
            let reader = try? Curve25519.Signing.PublicKey(rawRepresentation: key),
            reader.isValidSignature(proof.suffix(64), for: message(challenge))
        else { return false }
        let blob = Data([0, 0, 0, 11]) + Data("ssh-ed25519".utf8) + Data([0, 0, 0, 32]) + key
        let limits =
            "from=\"10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,100.64.0.0/10,169.254.0.0/16,fc00::/7\",restrict,pty"
        let line = Data("\(limits) ssh-ed25519 \(blob.base64EncodedString()) dendro-remote".utf8)
        return allowed.split(separator: 10).contains { $0 == line }
    }

    /// Another program of the Mac could start this app. Without the key of the PC, it would get
    /// nothing to see.
    func authenticate(_ wire: Wire) throws {
        var random = SystemRandomNumberGenerator()
        let challenge = Data((0..<32).map { _ in UInt8.random(in: .min ... .max, using: &random) })
        try wire.send(.hello, challenge)
        let proof = try wire.read(96)
        let file = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".ssh/authorized_keys")
        guard let allowed = try? Data(contentsOf: file),
            accepts(proof, challenge: challenge, allowed: allowed)
        else { throw Fault.key }
    }
}

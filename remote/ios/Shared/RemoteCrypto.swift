import CryptoKit
import Foundation

/// Same crypto as `src-tauri/src/remote.rs` and `remote/app/src/protocol/crypto.ts`:
/// ECDH P-256 pairing, then AES-256-GCM per device with a fixed associated data.
enum RemoteCrypto {
    static let associatedData = Data("sinew-remote-v1".utf8)
    static let pairingLabel = Data("sinew-remote-pairing-v1".utf8)
    private static let tagLength = 16

    struct Envelope {
        var nonce: String
        var ciphertext: String

        var json: [String: Any] { ["nonce": nonce, "ciphertext": ciphertext] }

        init(nonce: String, ciphertext: String) {
            self.nonce = nonce
            self.ciphertext = ciphertext
        }

        init?(json: Any?) {
            guard let dict = json as? [String: Any],
                  let nonce = dict["nonce"] as? String,
                  let ciphertext = dict["ciphertext"] as? String else { return nil }
            self.init(nonce: nonce, ciphertext: ciphertext)
        }
    }

    /// WebCrypto's AES-GCM output is the ciphertext followed by the 16-byte tag.
    static func encrypt(_ plaintext: Data, key: SymmetricKey) throws -> Envelope {
        let nonce = AES.GCM.Nonce()
        let box = try AES.GCM.seal(plaintext, using: key, nonce: nonce, authenticating: associatedData)
        let nonceData = nonce.withUnsafeBytes { Data($0) }
        return Envelope(
            nonce: nonceData.base64EncodedString(),
            ciphertext: (box.ciphertext + box.tag).base64EncodedString()
        )
    }

    static func decrypt(_ envelope: Envelope, key: SymmetricKey) throws -> Data {
        guard let nonceData = Data(base64Encoded: envelope.nonce),
              let combined = Data(base64Encoded: envelope.ciphertext),
              combined.count >= tagLength else { throw RemoteError.unreadable }
        let box = try AES.GCM.SealedBox(
            nonce: AES.GCM.Nonce(data: nonceData),
            ciphertext: combined.prefix(combined.count - tagLength),
            tag: combined.suffix(tagLength)
        )
        return try AES.GCM.open(box, using: key, authenticating: associatedData)
    }

    static func encryptJSON(_ value: [String: Any], key: SymmetricKey) throws -> Envelope {
        try encrypt(JSONSerialization.data(withJSONObject: value), key: key)
    }

    static func decryptJSON(_ envelope: Envelope, key: SymmetricKey) throws -> [String: Any] {
        let data = try decrypt(envelope, key: key)
        guard let object = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw RemoteError.unreadable
        }
        return object
    }

    /// SHA-256(label ‖ shared secret ‖ Mac public key ‖ phone public key ‖ code), as in `derivePairingKey`.
    static func pairingKey(
        privateKey: P256.KeyAgreement.PrivateKey,
        macPublicKeyBase64: String,
        code: String
    ) throws -> SymmetricKey {
        guard let macRaw = Data(base64Encoded: macPublicKeyBase64) else { throw RemoteError.unreadable }
        let macPublic = try P256.KeyAgreement.PublicKey(x963Representation: macRaw)
        let shared = try privateKey.sharedSecretFromKeyAgreement(with: macPublic)
        var hasher = SHA256()
        hasher.update(data: pairingLabel)
        shared.withUnsafeBytes { hasher.update(bufferPointer: $0) }
        hasher.update(data: macRaw)
        hasher.update(data: privateKey.publicKey.x963Representation)
        hasher.update(data: Data(code.utf8))
        return SymmetricKey(data: Data(hasher.finalize()))
    }

    static func deviceKey(base64 secret: String) throws -> SymmetricKey {
        guard let raw = Data(base64Encoded: secret), [16, 24, 32].contains(raw.count) else { throw RemoteError.unreadable }
        return SymmetricKey(data: raw)
    }

    static func randomId(_ prefix: String) -> String {
        var bytes = [UInt8](repeating: 0, count: 12)
        _ = SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes)
        let encoded = Data(bytes).base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
        return "\(prefix)_\(encoded)"
    }
}

enum RemoteError: LocalizedError {
    case notPaired
    case unreadable
    case timeout
    case offline
    case macOffline
    case refused(String)

    var errorDescription: String? {
        switch self {
        case .notPaired: return "Cet iPhone n'est relié à aucun Mac."
        case .unreadable: return "Réponse du Mac illisible."
        case .timeout: return "Le Mac ne répond pas."
        case .offline: return "Pas de connexion. Vérifie ta connexion Internet."
        case .macOffline: return "Le Mac n'est pas joignable."
        case .refused(let message): return message
        }
    }
}

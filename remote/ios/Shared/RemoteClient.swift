import CryptoKit
import Foundation

/// One WebSocket to the relay, speaking the phone protocol of `remote/app/src/protocol/client.ts`.
/// Used for a long-lived connection by the app and for one-shot fetches by the widget and intents.
final class RemoteClient: @unchecked Sendable {
    let pairing: Pairing
    private let key: SymmetricKey
    private let lock = NSLock()
    private var task: URLSessionWebSocketTask?
    private var pending: [String: CheckedContinuation<Any, Error>] = [:]
    private var macWaiters: [CheckedContinuation<Bool, Never>] = []
    private var macKnown = false
    private var macReachable = false
    private var closed = false

    /// Called on a background queue.
    var onMacStatus: ((Bool) -> Void)?
    /// Unsolicited payloads: `agent_event`, `active_turns_changed`.
    var onPayload: (([String: Any]) -> Void)?
    /// The socket ended. `replaced` means another connection with this pairing took over (close code 4000).
    var onClose: ((_ replaced: Bool) -> Void)?
    var onRevoked: (() -> Void)?

    init(pairing: Pairing) throws {
        self.pairing = pairing
        self.key = try RemoteCrypto.deviceKey(base64: pairing.deviceSecret)
    }

    var isMacReachable: Bool { lock.withLock { macReachable } }

    func connect() {
        guard let url = URL(string: pairing.socketUrl) else { return }
        let task = URLSession.shared.webSocketTask(with: url)
        task.maximumMessageSize = 32 * 1024 * 1024
        lock.withLock { self.task = task }
        task.resume()
        sendFrame(["kind": "phone_hello", "pcId": pairing.pcId, "deviceId": pairing.deviceId, "protocolVersion": 1])
        receive(on: task)
    }

    func close() {
        let (task, waiters, pending) = lock.withLock { () -> (URLSessionWebSocketTask?, [CheckedContinuation<Bool, Never>], [CheckedContinuation<Any, Error>]) in
            closed = true
            let result = (self.task, macWaiters, Array(self.pending.values))
            self.task = nil
            macWaiters = []
            self.pending = [:]
            return result
        }
        task?.cancel(with: .normalClosure, reason: nil)
        waiters.forEach { $0.resume(returning: false) }
        pending.forEach { $0.resume(throwing: RemoteError.offline) }
    }

    /// The relay answers `{"kind":"ping"}` itself; send every 25 s while connected.
    func ping() {
        sendFrame(["kind": "ping"])
    }

    /// Waits for the relay's first `pc_status`.
    func waitForMac(timeout: TimeInterval = 6) async -> Bool {
        await withCheckedContinuation { (continuation: CheckedContinuation<Bool, Never>) in
            let answer: Bool? = lock.withLock {
                if macKnown || closed { return macReachable }
                macWaiters.append(continuation)
                return nil
            }
            if let answer {
                continuation.resume(returning: answer)
                return
            }
            DispatchQueue.global().asyncAfter(deadline: .now() + timeout) { [weak self] in
                self?.resolveMacWaiters()
            }
        }
    }

    /// Sends an encrypted command and returns the Mac's `data`.
    func command(_ command: [String: Any], timeout: TimeInterval = 30) async throws -> Any {
        let requestId = RemoteCrypto.randomId("req")
        let envelope = try RemoteCrypto.encryptJSON(
            ["requestId": requestId, "token": pairing.deviceToken, "command": command],
            key: key
        )
        return try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Any, Error>) in
            let isClosed = lock.withLock { () -> Bool in
                if closed { return true }
                pending[requestId] = continuation
                return false
            }
            if isClosed {
                continuation.resume(throwing: RemoteError.offline)
                return
            }
            sendFrame(["kind": "phone_cipher", "deviceId": pairing.deviceId, "envelope": envelope.json])
            DispatchQueue.global().asyncAfter(deadline: .now() + timeout) { [weak self] in
                self?.finish(requestId, .failure(RemoteError.timeout))
            }
        }
    }

    // MARK: - Frames

    private func sendFrame(_ frame: [String: Any]) {
        guard let task = lock.withLock({ self.task }),
              let data = try? JSONSerialization.data(withJSONObject: frame),
              let text = String(data: data, encoding: .utf8) else { return }
        task.send(.string(text)) { _ in }
    }

    private func receive(on task: URLSessionWebSocketTask) {
        task.receive { [weak self] result in
            guard let self else { return }
            switch result {
            case .success(let message):
                let data: Data?
                switch message {
                case .string(let text): data = text.data(using: .utf8)
                case .data(let raw): data = raw
                @unknown default: data = nil
                }
                if let data, let frame = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                    self.handle(frame)
                }
                self.receive(on: task)
            case .failure:
                let replaced = task.closeCode.rawValue == 4000
                let isCurrent = self.lock.withLock { self.task === task }
                guard isCurrent else { return }
                self.close()
                self.onClose?(replaced)
            }
        }
    }

    private func handle(_ frame: [String: Any]) {
        switch frame["kind"] as? String {
        case "pc_status":
            let reachable = frame["reachable"] as? Bool ?? false
            lock.withLock {
                macKnown = true
                macReachable = reachable
            }
            resolveMacWaiters()
            onMacStatus?(reachable)
        case "device_revoked":
            close()
            onRevoked?()
        case "pc_cipher":
            guard let envelope = RemoteCrypto.Envelope(json: frame["envelope"]),
                  let payload = try? RemoteCrypto.decryptJSON(envelope, key: key) else { return }
            if payload["type"] as? String == "response", let requestId = payload["request_id"] as? String {
                if payload["ok"] as? Bool == true {
                    finish(requestId, .success(payload["data"] ?? NSNull()))
                } else {
                    let message = payload["error"] as? String ?? "Le Mac a refusé la demande."
                    finish(requestId, .failure(RemoteError.refused(message)))
                }
            } else {
                onPayload?(payload)
            }
        default:
            break
        }
    }

    private func finish(_ requestId: String, _ result: Result<Any, Error>) {
        let continuation = lock.withLock { pending.removeValue(forKey: requestId) }
        continuation?.resume(with: result)
    }

    private func resolveMacWaiters() {
        let (waiters, reachable) = lock.withLock { () -> ([CheckedContinuation<Bool, Never>], Bool) in
            let waiters = macWaiters
            macWaiters = []
            return (waiters, macReachable)
        }
        waiters.forEach { $0.resume(returning: reachable) }
    }

    // MARK: - Pairing

    private static let pairingErrors: [String: String] = [
        "invalid pairing code": "Code incorrect.",
        "pairing is not open": "L'appairage n'est pas ouvert sur le Mac.",
        "pairing is temporarily locked": "Trop d'essais. Réessaie dans une minute.",
        "Pairing code expired or not found.": "Code expiré ou inconnu. Ouvre un nouvel appairage sur le Mac.",
        "PC unreachable.": "Le Mac n'est pas joignable.",
    ]

    /// Pairs as a new device (the Mac lists it next to the PWA) and returns the granted session.
    static func pair(socketUrl: String, code: String, deviceName: String) async throws -> Pairing {
        guard let url = URL(string: socketUrl), ["ws", "wss"].contains(url.scheme ?? "") else {
            throw RemoteError.refused("Adresse du relais invalide (ws:// ou wss://).")
        }
        let privateKey = P256.KeyAgreement.PrivateKey()
        let task = URLSession.shared.webSocketTask(with: url)
        task.resume()
        defer { task.cancel(with: .normalClosure, reason: nil) }
        // Ends a pending receive if the Mac stays silent.
        let timer = DispatchWorkItem { task.cancel(with: .goingAway, reason: nil) }
        DispatchQueue.global().asyncAfter(deadline: .now() + 20, execute: timer)
        defer { timer.cancel() }

        let request: [String: Any] = [
            "kind": "phone_pair_request",
            "code": code,
            "deviceName": deviceName,
            "phonePublicKey": privateKey.publicKey.x963Representation.base64EncodedString(),
        ]
        let requestData = try JSONSerialization.data(withJSONObject: request)
        do {
            try await task.send(.string(String(decoding: requestData, as: UTF8.self)))
        } catch {
            throw RemoteError.offline
        }

        while true {
            let message: URLSessionWebSocketTask.Message
            do {
                message = try await task.receive()
            } catch {
                throw RemoteError.refused("Le Mac n'a pas répondu. Vérifie que l'appairage est ouvert et ta connexion Internet.")
            }
            guard case .string(let text) = message,
                  let frame = try? JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any],
                  frame["kind"] as? String == "pairing_response" else { continue }
            guard frame["accepted"] as? Bool == true,
                  let macKey = frame["pcPublicKey"] as? String,
                  let envelope = RemoteCrypto.Envelope(json: frame["encrypted"]) else {
                let error = frame["error"] as? String ?? ""
                throw RemoteError.refused(pairingErrors[error] ?? (error.isEmpty ? "Appairage refusé." : error))
            }
            do {
                let pairingKey = try RemoteCrypto.pairingKey(privateKey: privateKey, macPublicKeyBase64: macKey, code: code)
                let grant = try RemoteCrypto.decryptJSON(envelope, key: pairingKey)
                guard let pcId = grant["pcId"] as? String,
                      let deviceId = grant["deviceId"] as? String,
                      let deviceToken = grant["deviceToken"] as? String,
                      let deviceSecret = grant["deviceSecret"] as? String else { throw RemoteError.unreadable }
                return Pairing(
                    pcId: pcId,
                    relayUrl: grant["relayUrl"] as? String ?? socketUrl,
                    deviceId: deviceId,
                    deviceName: grant["deviceName"] as? String ?? deviceName,
                    deviceToken: deviceToken,
                    deviceSecret: deviceSecret,
                    socketUrl: socketUrl
                )
            } catch {
                throw RemoteError.refused("Réponse du Mac illisible. Recommence l'appairage.")
            }
        }
    }
}

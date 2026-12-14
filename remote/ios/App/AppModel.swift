import SwiftUI
import UIKit
import WidgetKit

/// The app's live connection to the Mac. While the app is open it streams the tracked conversation
/// and feeds the widget; in the background the socket is closed and the widget fetches on its own.
@MainActor
final class AppModel: ObservableObject {
    static let shared = AppModel()

    @Published private(set) var pairing: Pairing? = PairingStore.load()
    @Published private(set) var macOnline = false
    @Published private(set) var connecting = false
    @Published private(set) var overview: Overview?
    @Published private(set) var conversation: LoadedConversation?
    @Published private(set) var live: LiveTurn?
    /// How the last turn ended when it was not a normal finish (error, stop).
    @Published private(set) var ending: String?
    @Published private(set) var sending = false
    @Published var error: String?
    /// Bumped by `claakeremote://compose` to focus the prompt field.
    @Published private(set) var composeRequest = 0
    /// The picked conversation (nil = follow the running one), shared with the widget.
    @Published private(set) var tracked: String? = TrackedConversation.id

    private var client: RemoteClient?
    private var pingTimer: Timer?
    private var snapshotTask: Task<Void, Never>?
    private var wanted: String?
    /// Conversation asked by a widget link before the list was loaded.
    private var pendingOpen: String?
    private var active = false

    var isRunning: Bool { live != nil }
    var followsActive: Bool { tracked == nil }

    // MARK: - Lifecycle

    func scenePhaseChanged(_ phase: ScenePhase) {
        switch phase {
        case .active:
            active = true
            start()
        case .background:
            active = false
            stop()
            publishSnapshot(fromApp: false)
        default:
            break
        }
    }

    func start() {
        guard client == nil, let pairing else { return }
        let client: RemoteClient
        do {
            client = try RemoteClient(pairing: pairing)
        } catch {
            self.error = error.localizedDescription
            return
        }
        self.client = client
        connecting = true
        // Callbacks arrive on URLSession's queue; DispatchQueue.main keeps their order.
        client.onMacStatus = { [weak self, weak client] reachable in
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    guard let client else { return }
                    self?.macStatusChanged(reachable, client: client)
                }
            }
        }
        client.onPayload = { [weak self, weak client] payload in
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    guard let client else { return }
                    self?.handle(payload, client: client)
                }
            }
        }
        client.onClose = { [weak self, weak client] replaced in
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    guard let client else { return }
                    self?.socketClosed(client: client, replaced: replaced)
                }
            }
        }
        client.onRevoked = { [weak self] in
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    self?.forget()
                    self?.error = "Ce téléphone a été retiré sur le Mac. Relie-le à nouveau."
                }
            }
        }
        client.connect()
        pingTimer?.invalidate()
        pingTimer = Timer.scheduledTimer(withTimeInterval: 25, repeats: true) { [weak client] _ in
            client?.ping()
        }
    }

    func stop() {
        pingTimer?.invalidate()
        pingTimer = nil
        client?.close()
        client = nil
        macOnline = false
        connecting = false
    }

    private func socketClosed(client closed: RemoteClient, replaced: Bool) {
        guard client === closed else { return }
        stop()
        guard active else { return }
        // A widget refresh with the same pairing takes the relay slot (code 4000): take it back shortly.
        DispatchQueue.main.asyncAfter(deadline: .now() + (replaced ? 3 : 2)) { [weak self] in
            MainActor.assumeIsolated {
                guard let self, self.active else { return }
                self.start()
            }
        }
    }

    private func macStatusChanged(_ reachable: Bool, client source: RemoteClient) {
        guard client === source else { return }
        connecting = false
        macOnline = reachable
        if reachable {
            Task { await refresh() }
        } else {
            publishSnapshot(fromApp: true)
        }
    }

    // MARK: - Pairing

    func pair(input: String, relay: String) async {
        let (code, socketUrl) = Self.parsePairingInput(input, relay: relay)
        guard code.count >= 4 else {
            error = "Entre le code affiché sur le Mac."
            return
        }
        do {
            let pairing = try await RemoteClient.pair(
                socketUrl: socketUrl,
                code: code,
                deviceName: "\(UIDevice.current.name) · widget"
            )
            try PairingStore.save(pairing)
            self.pairing = pairing
            error = nil
            start()
        } catch {
            self.error = error.localizedDescription
        }
    }

    /// Accepts the bare code or the Mac's pairing link (`https://relay/?code=123456`).
    static func parsePairingInput(_ input: String, relay: String) -> (code: String, socketUrl: String) {
        let trimmed = input.trimmingCharacters(in: .whitespacesAndNewlines)
        var socketUrl = relay.trimmingCharacters(in: .whitespacesAndNewlines)
        if let components = URLComponents(string: trimmed),
           let host = components.host,
           let code = components.queryItems?.first(where: { $0.name == "code" })?.value {
            let scheme = components.scheme == "http" ? "ws" : "wss"
            let port = components.port.map { ":\($0)" } ?? ""
            socketUrl = "\(scheme)://\(host)\(port)/ws"
            return (code, socketUrl)
        }
        return (trimmed.filter(\.isNumber), socketUrl.isEmpty ? RemoteConfig.defaultRelay : socketUrl)
    }

    func forget() {
        stop()
        PairingStore.clear()
        TrackedConversation.id = nil
        tracked = nil
        pairing = nil
        overview = nil
        conversation = nil
        live = nil
        SnapshotStore.save(.unpaired)
        WidgetCenter.shared.reloadAllTimelines()
    }

    // MARK: - Conversations

    func refresh() async {
        guard let client, macOnline else { return }
        do {
            let overview = try await RemoteAPI.overview(client)
            self.overview = overview
            let pending = pendingOpen.flatMap { id in overview.conversations.first { $0.id == id } }
            pendingOpen = nil
            if let target = pending ?? overview.preferredConversation(tracked: tracked) {
                await open(target.id)
            } else {
                conversation = nil
                live = nil
                publishSnapshot(fromApp: true)
            }
        } catch {
            self.error = error.localizedDescription
        }
    }

    /// `nil` follows whichever conversation is running (or the latest one).
    func follow(_ id: String?) {
        TrackedConversation.id = id
        tracked = id
        guard let overview, let target = overview.preferredConversation(tracked: id) else { return }
        Task { await open(target.id) }
    }

    private func open(_ id: String) async {
        guard let client else { return }
        wanted = id
        do {
            let loaded = try await RemoteAPI.load(client, id: id)
            guard wanted == id else { return }
            var running: LiveTurn?
            if overview?.activeTurns[id] != nil {
                running = try await RemoteAPI.replay(client, id: id, after: 0)
                guard wanted == id else { return }
            }
            if conversation?.id != id { ending = nil }
            conversation = loaded
            // Events that arrived during the replay are already folded in when they are newer.
            if let current = live, let running, current.latestSequence > running.latestSequence {
                live = current
            } else {
                live = running
            }
            publishSnapshot(fromApp: true)
        } catch {
            self.error = error.localizedDescription
        }
    }

    func newConversation() async {
        guard let client else { return }
        do {
            let data = try await client.command(["type": "create_conversation"]) as? [String: Any]
            let created = (data?["activeConversation"] as? [String: Any])?["id"] as? String
            let overview = try await RemoteAPI.overview(client)
            self.overview = overview
            if let created {
                TrackedConversation.id = created
                tracked = created
                await open(created)
            }
        } catch {
            self.error = error.localizedDescription
        }
    }

    // MARK: - Prompting

    @discardableResult
    func send(_ text: String) async -> Bool {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return false }
        guard let client, macOnline, let conversation else {
            error = RemoteError.macOffline.localizedDescription
            return false
        }
        sending = true
        defer { sending = false }
        do {
            try await RemoteAPI.send(client, conversation: conversation, text: text)
            self.conversation = conversation.appendingPrompt(text)
            ending = nil
            if live == nil {
                var started = LiveTurn()
                started.startedAt = Date()
                started.activity = "Envoyé, le Mac démarre…"
                live = started
            }
            publishSnapshot(fromApp: true)
            return true
        } catch {
            self.error = error.localizedDescription
            return false
        }
    }

    func cancelTurn() async {
        guard let client, let id = conversation?.id else { return }
        do {
            try await RemoteAPI.cancel(client, id: id)
        } catch {
            self.error = error.localizedDescription
        }
    }

    /// For Siri and Shortcuts: connects if needed, then sends to the tracked conversation.
    func sendFromIntent(_ text: String) async throws -> String {
        guard pairing != nil else { throw RemoteError.notPaired }
        let wasConnected = client != nil
        start()
        defer { if !wasConnected && !active { stop() } }
        let begin = Date()
        while Date().timeIntervalSince(begin) < 10 {
            if macOnline && conversation != nil { break }
            // The relay said the Mac is away: no need to wait the full delay.
            if !connecting && !macOnline && Date().timeIntervalSince(begin) > 4 { break }
            try await Task.sleep(nanoseconds: 200_000_000)
        }
        guard macOnline else { throw RemoteError.macOffline }
        guard let conversation else { throw RemoteError.refused("Aucune conversation ouverte sur le Mac.") }
        if isRunning { throw RemoteError.refused("Un tour est déjà en cours dans « \(conversation.title) ».") }
        guard await send(text) else { throw RemoteError.refused(error ?? "Envoi impossible.") }
        return conversation.title
    }

    func handle(url: URL) {
        guard url.scheme == RemoteConfig.urlScheme else { return }
        let id = URLComponents(url: url, resolvingAgainstBaseURL: false)?
            .queryItems?.first(where: { $0.name == "conversation" })?.value
        if let id, id != conversation?.id {
            if overview?.conversations.contains(where: { $0.id == id }) == true, client != nil {
                Task { await open(id) }
            } else {
                pendingOpen = id
            }
        }
        if url.host == "compose" { composeRequest += 1 }
    }

    // MARK: - Live events

    private func handle(_ payload: [String: Any], client source: RemoteClient) {
        guard client === source else { return }
        switch payload["type"] as? String {
        case "agent_event":
            guard let id = payload["conversation_id"] as? String,
                  let event = payload["event"] as? [String: Any] else { return }
            if id != conversation?.id {
                if followsActive, event["type"] as? String == "turn_started" { Task { await open(id) } }
                return
            }
            let sequence = payload["sequence"] as? Int
            if let sequence, let live, sequence <= live.latestSequence { return }
            switch event["type"] as? String {
            case "turn_finished":
                ending = live?.error
                live = nil
                Task { await reloadAfterTurn(id) }
            default:
                var current = live ?? LiveTurn()
                if current.startedAt == nil { current.startedAt = Date() }
                current.apply(event, sequence: sequence)
                live = current
                scheduleSnapshot()
            }
        case "active_turns_changed":
            let turns = ActiveTurn.list(payload["active_turns"])
            overview?.activeTurns = turns
            if let id = conversation?.id {
                if turns[id] == nil, live != nil {
                    live = nil
                    Task { await reloadAfterTurn(id) }
                } else if let turn = turns[id], live == nil {
                    var started = LiveTurn()
                    started.startedAt = turn.startedAt
                    live = started
                    scheduleSnapshot()
                }
            }
            if followsActive, let other = turns.keys.first(where: { $0 != conversation?.id }), turns[conversation?.id ?? ""] == nil {
                Task { await open(other) }
            }
        default:
            break
        }
    }

    private func reloadAfterTurn(_ id: String) async {
        guard let client else { return }
        do {
            let overview = try await RemoteAPI.overview(client)
            self.overview = overview
            guard wanted == id, conversation?.id == id else { return }
            conversation = try await RemoteAPI.load(client, id: id)
            publishSnapshot(fromApp: true)
        } catch {
            self.error = error.localizedDescription
        }
    }

    // MARK: - Widget

    /// Streaming would reload the widget on every token: batch to one update every 3 s.
    private func scheduleSnapshot() {
        guard snapshotTask == nil else { return }
        snapshotTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 3_000_000_000)
            guard let self else { return }
            self.snapshotTask = nil
            self.publishSnapshot(fromApp: true)
        }
    }

    private func publishSnapshot(fromApp: Bool) {
        let snapshot: WidgetSnapshot
        if pairing == nil {
            snapshot = .unpaired
        } else if let overview, let conversation, macOnline || !fromApp {
            snapshot = WidgetSnapshot.make(overview: overview, conversation: conversation, live: live, fromApp: fromApp)
        } else if let cached = SnapshotStore.load() {
            snapshot = macOnline ? cached : cached.markedOffline()
        } else {
            return
        }
        SnapshotStore.save(snapshot)
        WidgetCenter.shared.reloadTimelines(ofKind: RemoteConfig.widgetKind)
    }
}

extension LoadedConversation {
    /// Shows the prompt right away; the Mac's copy replaces it after the turn.
    func appendingPrompt(_ text: String) -> LoadedConversation {
        var copy = self
        copy.lines.append(ChatLine(id: (lines.map(\.id).max() ?? 0) + 100_000, role: .user, text: text, tools: []))
        return copy
    }
}

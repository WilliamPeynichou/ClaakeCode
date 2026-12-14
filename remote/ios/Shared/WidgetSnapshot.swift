import Foundation

/// What the widget shows. The app writes it while open; the widget fetches it itself otherwise.
struct WidgetSnapshot: Codable, Equatable {
    enum State: String, Codable {
        case unpaired, macOffline, idle, running, waiting, failed
    }

    var state: State
    var conversationId: String?
    var title: String
    var workspace: String
    var activity: String
    var prompt: String
    var reply: String
    var turnStartedAt: Date?
    var updatedAt: Date
    /// Written by the app's live connection (fresh enough for the widget to skip its own fetch).
    var fromApp: Bool

    static let unpaired = WidgetSnapshot(
        state: .unpaired, conversationId: nil, title: "Claake Remote", workspace: "",
        activity: "Ouvre l'app pour relier ton Mac", prompt: "", reply: "",
        turnStartedAt: nil, updatedAt: Date(), fromApp: false
    )

    static let placeholder = WidgetSnapshot(
        state: .running, conversationId: nil, title: "Refonte de l'accueil", workspace: "ClaakeCode",
        activity: "Outil : edit_file", prompt: "Rends l'écran d'accueil plus aéré",
        reply: "J'ai espacé les champs récents et agrandi le titre. Je vérifie maintenant le mode sombre…",
        turnStartedAt: Date().addingTimeInterval(-95), updatedAt: Date(), fromApp: false
    )

    static func make(
        overview: Overview,
        conversation: LoadedConversation,
        live: LiveTurn?,
        fromApp: Bool
    ) -> WidgetSnapshot {
        var snapshot = WidgetSnapshot(
            state: .idle,
            conversationId: conversation.id,
            title: conversation.title,
            workspace: overview.workspaceName,
            activity: "Terminé",
            prompt: preview(conversation.lastPrompt),
            reply: preview(conversation.lastReply),
            turnStartedAt: nil,
            updatedAt: Date(),
            fromApp: fromApp
        )
        guard let live else { return snapshot }
        snapshot.turnStartedAt = live.startedAt ?? overview.activeTurns[conversation.id]?.startedAt
        if let error = live.error {
            snapshot.state = .failed
            snapshot.activity = error
        } else if let waiting = live.waitingLabel {
            snapshot.state = .waiting
            snapshot.activity = waiting
        } else {
            snapshot.state = .running
            snapshot.activity = live.activity
        }
        // While a turn runs, the previous answer would be misleading: show only what is being written.
        snapshot.reply = preview(live.text, keepEnd: true)
        return snapshot
    }

    func markedOffline() -> WidgetSnapshot {
        var copy = self
        copy.state = .macOffline
        copy.activity = "Mac hors ligne"
        copy.fromApp = false
        return copy
    }

    /// Plain text for small surfaces: no code fences, headings or emphasis markers.
    static func preview(_ text: String, limit: Int = 600, keepEnd: Bool = false) -> String {
        var lines: [String] = []
        var inCode = false
        for raw in text.components(separatedBy: .newlines) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            if line.hasPrefix("```") { inCode.toggle(); continue }
            if line.isEmpty { continue }
            var cleaned = inCode ? line : line.replacingOccurrences(of: #"^(#{1,6}\s+|[-*+]\s+|>\s?)"#, with: "", options: .regularExpression)
            cleaned = cleaned.replacingOccurrences(of: "**", with: "").replacingOccurrences(of: "`", with: "")
            lines.append(cleaned)
        }
        let joined = lines.joined(separator: "\n")
        guard joined.count > limit else { return joined }
        return keepEnd ? "…" + String(joined.suffix(limit)) : String(joined.prefix(limit)) + "…"
    }
}

enum SnapshotStore {
    private static let key = "claake.remote.widgetSnapshot"

    static func load() -> WidgetSnapshot? {
        guard let data = RemoteConfig.defaults.data(forKey: key) else { return nil }
        return try? JSONDecoder().decode(WidgetSnapshot.self, from: data)
    }

    static func save(_ snapshot: WidgetSnapshot) {
        guard let data = try? JSONEncoder().encode(snapshot) else { return }
        RemoteConfig.defaults.set(data, forKey: key)
    }

    static func clear() {
        RemoteConfig.defaults.removeObject(forKey: key)
    }
}

/// One-shot fetch for the widget's timeline: connect, read the tracked conversation, disconnect.
enum SnapshotFetcher {
    static func fetch() async -> WidgetSnapshot {
        guard let pairing = PairingStore.load(), let client = try? RemoteClient(pairing: pairing) else {
            return .unpaired
        }
        let cached = SnapshotStore.load()
        client.connect()
        defer { client.close() }
        guard await client.waitForMac() else {
            return (cached ?? .unpaired).markedOffline()
        }
        do {
            let overview = try await RemoteAPI.overview(client)
            guard let info = overview.preferredConversation(tracked: TrackedConversation.id) else {
                var empty = WidgetSnapshot.unpaired
                empty.state = .idle
                empty.workspace = overview.workspaceName
                empty.activity = "Aucune conversation"
                return empty
            }
            let conversation = try await RemoteAPI.load(client, id: info.id)
            var live: LiveTurn?
            if let turn = overview.activeTurns[info.id] {
                // The latest events are enough for the status and the end of the answer.
                live = try await RemoteAPI.replay(client, id: info.id, after: max(0, turn.latestSequence - 400))
            }
            return WidgetSnapshot.make(overview: overview, conversation: conversation, live: live, fromApp: false)
        } catch {
            return cached ?? .unpaired
        }
    }
}

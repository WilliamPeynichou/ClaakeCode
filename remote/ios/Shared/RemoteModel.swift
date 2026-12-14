import Foundation

// Read-only views of the Mac's JSON (src/types.ts), parsed loosely: unknown fields are ignored.

struct ConversationInfo: Identifiable, Hashable {
    let id: String
    let title: String
    let updatedAt: Date
    let isRLM: Bool

    init?(json: Any) {
        guard let dict = json as? [String: Any], let id = dict["id"] as? String else { return nil }
        self.id = id
        let title = (dict["title"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        self.title = title.isEmpty ? "Nouvelle conversation" : title
        self.updatedAt = Date(timeIntervalSince1970: (dict["updatedAtMs"] as? Double ?? 0) / 1000)
        self.isRLM = dict["harness"] as? String == "rlm"
    }
}

struct ActiveTurn: Hashable {
    let conversationId: String
    let startedAt: Date
    let latestSequence: Int

    init?(json: Any) {
        guard let dict = json as? [String: Any], let id = dict["conversationId"] as? String else { return nil }
        conversationId = id
        startedAt = Date(timeIntervalSince1970: (dict["startedAtMs"] as? Double ?? 0) / 1000)
        latestSequence = dict["latestSequence"] as? Int ?? 0
    }

    static func list(_ json: Any?) -> [String: ActiveTurn] {
        let turns = (json as? [Any] ?? []).compactMap(ActiveTurn.init(json:))
        return Dictionary(turns.map { ($0.conversationId, $0) }, uniquingKeysWith: { first, _ in first })
    }
}

struct Overview {
    var workspaceName: String
    var conversations: [ConversationInfo]
    var activeTurns: [String: ActiveTurn]

    /// The picked conversation, else the running one, else the latest.
    func preferredConversation(tracked: String?) -> ConversationInfo? {
        if let tracked, let match = conversations.first(where: { $0.id == tracked }) { return match }
        let running = conversations.filter { activeTurns[$0.id] != nil }
        if let latestRunning = running.max(by: { $0.updatedAt < $1.updatedAt }) { return latestRunning }
        return conversations.max(by: { $0.updatedAt < $1.updatedAt })
    }
}

struct ChatLine: Identifiable, Hashable, Codable {
    enum Role: String, Codable { case user, assistant }
    let id: Int
    let role: Role
    let text: String
    let tools: [String]
}

struct LoadedConversation {
    let id: String
    let title: String
    var lines: [ChatLine]
    let mode: String
    let model: [String: Any]

    init?(json: Any) {
        guard let dict = json as? [String: Any], let id = dict["id"] as? String else { return nil }
        self.id = id
        let title = (dict["title"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        self.title = title.isEmpty ? "Nouvelle conversation" : title

        var lines: [ChatLine] = []
        for (index, message) in (dict["history"] as? [Any] ?? []).enumerated() {
            guard let message = message as? [String: Any],
                  let role = ChatLine.Role(rawValue: message["role"] as? String ?? "") else { continue }
            let parts = message["parts"] as? [[String: Any]] ?? []
            let text = parts
                .filter { $0["type"] as? String == "text" && !Self.isHidden($0) }
                .compactMap { $0["text"] as? String }
                .joined(separator: "\n\n")
                .trimmingCharacters(in: .whitespacesAndNewlines)
            let tools = parts.filter { $0["type"] as? String == "tool_call" }.compactMap { $0["name"] as? String }
            if text.isEmpty && tools.isEmpty { continue }
            // Consecutive assistant messages (text, tools, text…) read as one answer.
            if role == .assistant, let last = lines.last, last.role == .assistant {
                lines[lines.count - 1] = ChatLine(
                    id: last.id,
                    role: .assistant,
                    text: [last.text, text].filter { !$0.isEmpty }.joined(separator: "\n\n"),
                    tools: last.tools + tools
                )
            } else {
                lines.append(ChatLine(id: index, role: role, text: text, tools: tools))
            }
        }
        self.lines = lines

        // Same rules as modeOf / sendDraft in remote/app/src/state.ts.
        let plan = (dict["planWorkflow"] as? [String: Any])?["status"] as? String ?? "idle"
        let goal = (dict["goalWorkflow"] as? [String: Any])?["status"] as? String ?? "idle"
        let mode = plan != "idle" ? "plan" : goal == "active" ? "goal" : "act"
        self.mode = mode
        let perMode = (dict["modeModelSettings"] as? [String: Any])?[mode] as? [String: Any]
        self.model = perMode ?? dict["model"] as? [String: Any] ?? [:]
    }

    /// Same rule as `visibleText` in remote/app/src/chat/blocks.ts.
    private static func isHidden(_ part: [String: Any]) -> Bool {
        guard let meta = part["meta"] as? [String: Any] else { return false }
        return ["attachment_context", "plan_control", "system_reminder"].contains { key in
            guard let value = meta[key], !(value is NSNull) else { return false }
            if let flag = value as? Bool { return flag }
            if let text = value as? String { return !text.isEmpty }
            return true
        }
    }

    var lastPrompt: String { lines.last(where: { $0.role == .user })?.text ?? "" }
    var lastReply: String { lines.last(where: { $0.role == .assistant && !$0.text.isEmpty })?.text ?? "" }

    var thinking: String {
        let levels = ["off", "low", "medium", "high", "xhigh", "max"]
        let effort = model["effort"] as? String
        if effort == "none" { return "off" }
        if let effort, levels.contains(effort) { return effort }
        let provider = model["provider"] as? String
        return provider == "google" || provider == "kimi" ? "high" : "medium"
    }

    func sendCommand(_ text: String) -> [String: Any] {
        var command: [String: Any] = [
            "type": "send_message",
            "conversation_id": id,
            "text": text,
            "attachments": [Any](),
            "mode": mode,
            "thinking": thinking,
            "voice": false,
        ]
        if let provider = model["provider"] as? String, let name = model["name"] as? String {
            command["model"] = ["provider": provider, "name": name]
        }
        return command
    }
}

/// What a running turn has done so far, folded from its agent events.
struct LiveTurn {
    var text = ""
    var activity = "Démarre…"
    var waiting: [String: String] = [:]
    var error: String?
    var startedAt: Date?
    var latestSequence = 0

    mutating func apply(_ event: [String: Any], sequence: Int? = nil) {
        if let sequence { latestSequence = max(latestSequence, sequence) }
        switch event["type"] as? String {
        case "turn_started", "thinking_started":
            activity = "Réfléchit…"
        case "text_started":
            text = ""
            activity = "Écrit…"
        case "text_chunk":
            text += event["delta"] as? String ?? ""
            activity = "Écrit…"
        case "tool_started":
            let name = event["name"] as? String ?? "outil"
            activity = "Outil : \(name)"
            if name == "question", let id = event["id"] as? String { waiting[id] = "Question" }
        case "tool_finished":
            if let id = event["id"] as? String { waiting.removeValue(forKey: id) }
            activity = "Réfléchit…"
        case "approval_requested":
            if let id = event["id"] as? String { waiting[id] = event["name"] as? String ?? "outil" }
        case "sub_agent_event":
            activity = "Sous-agent : \(event["agent_name"] as? String ?? "agent")"
        case "rate_limited":
            activity = "Limite atteinte, nouvel essai…"
        case "interrupted":
            error = "Arrêté."
        case "error":
            error = event["message"] as? String ?? "Erreur."
        default:
            break
        }
    }

    var waitingLabel: String? {
        guard let name = waiting.values.first else { return nil }
        return name == "Question" ? "Une question t'attend sur le Mac" : "Accord demandé pour « \(name) »"
    }
}

/// Phone commands used by the app, the widget and Siri.
enum RemoteAPI {
    static func overview(_ client: RemoteClient) async throws -> Overview {
        let data = try await client.command(["type": "bootstrap"]) as? [String: Any] ?? [:]
        let bootstrap = data["bootstrap"] as? [String: Any] ?? [:]
        let workspace = (bootstrap["workspace"] as? [String: Any])?["name"] as? String
        let path = data["workspacePath"] as? String ?? ""
        return Overview(
            workspaceName: workspace ?? URL(fileURLWithPath: path).lastPathComponent,
            conversations: (bootstrap["conversations"] as? [Any] ?? []).compactMap(ConversationInfo.init(json:)),
            activeTurns: ActiveTurn.list(data["activeTurns"])
        )
    }

    static func load(_ client: RemoteClient, id: String) async throws -> LoadedConversation {
        let data = try await client.command(["type": "load_conversation", "conversation_id": id])
        guard let conversation = LoadedConversation(json: data) else { throw RemoteError.unreadable }
        return conversation
    }

    /// Events of the running turn, from `after` (the Mac keeps the whole turn).
    static func replay(_ client: RemoteClient, id: String, after: Int) async throws -> LiveTurn? {
        let data = try await client.command([
            "type": "replay_active_turn_events", "conversation_id": id, "after_sequence": after,
        ]) as? [String: Any] ?? [:]
        guard data["active"] as? Bool == true else { return nil }
        var live = LiveTurn()
        if let started = data["startedAtMs"] as? Double { live.startedAt = Date(timeIntervalSince1970: started / 1000) }
        for entry in data["events"] as? [[String: Any]] ?? [] {
            guard let event = entry["event"] as? [String: Any] else { continue }
            live.apply(event, sequence: entry["sequence"] as? Int)
        }
        return live
    }

    static func send(_ client: RemoteClient, conversation: LoadedConversation, text: String) async throws {
        _ = try await client.command(conversation.sendCommand(text))
    }

    static func cancel(_ client: RemoteClient, id: String) async throws {
        _ = try await client.command(["type": "cancel_turn", "conversation_id": id])
    }
}

import AppIntents
import SwiftUI
import WidgetKit

struct SnapshotEntry: TimelineEntry {
    let date: Date
    let snapshot: WidgetSnapshot
}

struct SnapshotProvider: TimelineProvider {
    func placeholder(in context: Context) -> SnapshotEntry {
        SnapshotEntry(date: Date(), snapshot: .placeholder)
    }

    func getSnapshot(in context: Context, completion: @escaping (SnapshotEntry) -> Void) {
        if context.isPreview {
            completion(SnapshotEntry(date: Date(), snapshot: .placeholder))
            return
        }
        completion(SnapshotEntry(date: Date(), snapshot: SnapshotStore.load() ?? .unpaired))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<SnapshotEntry>) -> Void) {
        Task {
            let snapshot: WidgetSnapshot
            if let cached = SnapshotStore.load(), cached.fromApp, Date().timeIntervalSince(cached.updatedAt) < 45 {
                // The app is open and connected: a second socket would evict it from the relay.
                snapshot = cached
            } else {
                snapshot = await SnapshotFetcher.fetch()
                SnapshotStore.save(snapshot)
            }
            // iOS caps refreshes per day; ask more often while a turn runs.
            let busy = snapshot.state == .running || snapshot.state == .waiting
            let next = Date().addingTimeInterval(busy ? 120 : 15 * 60)
            completion(Timeline(entries: [SnapshotEntry(date: Date(), snapshot: snapshot)], policy: .after(next)))
        }
    }
}

// MARK: - Views

private extension WidgetSnapshot {
    var tint: Color {
        switch state {
        case .running: return .blue
        case .waiting: return .orange
        case .failed: return .red
        case .idle: return .green
        case .macOffline, .unpaired: return .secondary
        }
    }

    var statusLabel: String {
        switch state {
        case .running: return "En cours"
        case .waiting: return "En attente"
        case .failed: return "Erreur"
        case .idle: return "Terminé"
        case .macOffline: return "Hors ligne"
        case .unpaired: return "Non relié"
        }
    }

    var symbol: String {
        switch state {
        case .running: return "circle.dotted"
        case .waiting: return "hand.raised.fill"
        case .failed: return "exclamationmark.triangle.fill"
        case .idle: return "checkmark.circle.fill"
        case .macOffline: return "desktopcomputer.trianglebadge.exclamationmark"
        case .unpaired: return "link"
        }
    }

    func link(_ action: String) -> URL {
        var components = URLComponents()
        components.scheme = RemoteConfig.urlScheme
        components.host = action
        if let conversationId {
            components.queryItems = [URLQueryItem(name: "conversation", value: conversationId)]
        }
        return components.url ?? URL(string: "\(RemoteConfig.urlScheme)://open")!
    }

    /// The body text: the answer if there is one, else what the agent is doing.
    var bodyText: String {
        if !reply.isEmpty { return reply }
        if state == .running || state == .waiting || state == .failed { return activity }
        return prompt.isEmpty ? activity : "Toi : \(prompt)"
    }
}

struct StatusPill: View {
    let snapshot: WidgetSnapshot

    var body: some View {
        HStack(spacing: 4) {
            Image(systemName: snapshot.symbol)
                .font(.system(size: 10, weight: .bold))
            Text(snapshot.statusLabel)
                .font(.system(size: 11, weight: .semibold))
            if snapshot.state == .running, let started = snapshot.turnStartedAt {
                Text(started, style: .timer)
                    .font(.system(size: 11, weight: .medium).monospacedDigit())
                    .frame(maxWidth: 44, alignment: .leading)
            }
        }
        .foregroundStyle(snapshot.tint)
        .lineLimit(1)
    }
}

struct RefreshButton: View {
    var body: some View {
        Button(intent: RefreshWidgetIntent()) {
            Image(systemName: "arrow.clockwise")
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(.secondary)
                .frame(width: 26, height: 26)
                .background(Color.secondary.opacity(0.14), in: Circle())
        }
        .buttonStyle(.plain)
    }
}

struct SmallView: View {
    let snapshot: WidgetSnapshot

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                StatusPill(snapshot: snapshot)
                Spacer(minLength: 0)
            }
            Text(snapshot.title)
                .font(.system(size: 14, weight: .semibold))
                .lineLimit(2)
            Text(snapshot.bodyText)
                .font(.system(size: 12))
                .foregroundStyle(.secondary)
                .lineLimit(4)
            Spacer(minLength: 0)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .widgetURL(snapshot.link("open"))
    }
}

struct MediumView: View {
    let snapshot: WidgetSnapshot
    var lines = 3

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                StatusPill(snapshot: snapshot)
                if !snapshot.workspace.isEmpty {
                    Text("· \(snapshot.workspace)")
                        .font(.system(size: 11))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
                Spacer(minLength: 0)
                RefreshButton()
            }
            Text(snapshot.title)
                .font(.system(size: 15, weight: .semibold))
                .lineLimit(1)
            if lines > 4, !snapshot.prompt.isEmpty {
                Text("Toi : \(snapshot.prompt)")
                    .font(.system(size: 12, weight: .medium))
                    .lineLimit(3)
            }
            if (snapshot.state == .running || snapshot.state == .waiting), !snapshot.reply.isEmpty {
                Text(snapshot.activity)
                    .font(.system(size: 11, weight: .medium))
                    .foregroundStyle(snapshot.tint)
                    .lineLimit(1)
            }
            Text(snapshot.bodyText)
                .font(.system(size: 12))
                .foregroundStyle(.secondary)
                .lineLimit(lines)
            Spacer(minLength: 0)
            if snapshot.state != .unpaired {
                Link(destination: snapshot.link("compose")) {
                    HStack(spacing: 6) {
                        Image(systemName: "square.and.pencil")
                        Text("Écrire un prompt…")
                        Spacer(minLength: 0)
                    }
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(.secondary)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 7)
                    .background(Color.secondary.opacity(0.14), in: Capsule())
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .widgetURL(snapshot.link("open"))
    }
}

struct AccessoryView: View {
    let snapshot: WidgetSnapshot

    var body: some View {
        VStack(alignment: .leading, spacing: 1) {
            HStack(spacing: 4) {
                Image(systemName: snapshot.symbol)
                Text(snapshot.statusLabel).fontWeight(.semibold)
            }
            .font(.system(size: 13))
            Text(snapshot.title).font(.system(size: 13)).lineLimit(1)
            Text(snapshot.state == .idle ? snapshot.bodyText : snapshot.activity)
                .font(.system(size: 12))
                .foregroundStyle(.secondary)
                .lineLimit(1)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .widgetURL(snapshot.link("open"))
    }
}

struct ClaakeRemoteWidgetView: View {
    @Environment(\.widgetFamily) var family
    let entry: SnapshotEntry

    var body: some View {
        Group {
            switch family {
            case .systemSmall: SmallView(snapshot: entry.snapshot)
            case .systemLarge: MediumView(snapshot: entry.snapshot, lines: 12)
            case .accessoryRectangular: AccessoryView(snapshot: entry.snapshot)
            default: MediumView(snapshot: entry.snapshot)
            }
        }
        .containerBackground(.fill.tertiary, for: .widget)
    }
}

struct ClaakeRemoteWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: RemoteConfig.widgetKind, provider: SnapshotProvider()) { entry in
            ClaakeRemoteWidgetView(entry: entry)
        }
        .configurationDisplayName("Claake Remote")
        .description("Suis la conversation en cours sur ton Mac et envoie-lui un prompt.")
        .supportedFamilies([.systemSmall, .systemMedium, .systemLarge, .accessoryRectangular])
    }
}

@main
struct ClaakeRemoteWidgets: WidgetBundle {
    var body: some Widget {
        ClaakeRemoteWidget()
    }
}

#Preview(as: .systemMedium) {
    ClaakeRemoteWidget()
} timeline: {
    SnapshotEntry(date: .now, snapshot: .placeholder)
}

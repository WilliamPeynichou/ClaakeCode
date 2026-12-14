import SwiftUI
import UIKit

struct ConversationView: View {
    @EnvironmentObject private var model: AppModel
    @State private var draft = ""
    @State private var showSettings = false
    @FocusState private var composerFocused: Bool

    private var lines: [ChatLine] {
        Array((model.conversation?.lines ?? []).suffix(40))
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                StatusBar()
                ScrollViewReader { proxy in
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 14) {
                            if lines.isEmpty && model.live == nil {
                                EmptyState()
                            }
                            ForEach(lines) { line in
                                MessageRow(line: line)
                            }
                            if let live = model.live {
                                LiveRow(live: live)
                            }
                            if let ending = model.ending {
                                Label(ending, systemImage: "exclamationmark.triangle")
                                    .font(.footnote)
                                    .foregroundStyle(.orange)
                            }
                            Color.clear.frame(height: 1).id("bottom")
                        }
                        .padding(.horizontal)
                        .padding(.vertical, 12)
                    }
                    .scrollDismissesKeyboard(.interactively)
                    .onChange(of: lines.count) { scrollDown(proxy) }
                    .onChange(of: model.live?.text.count) { scrollDown(proxy) }
                    .onChange(of: model.conversation?.id) { scrollDown(proxy, animated: false) }
                }
                Composer(draft: $draft, focused: $composerFocused)
            }
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .principal) { ConversationMenu() }
                ToolbarItem(placement: .topBarTrailing) {
                    Button { showSettings = true } label: { Image(systemName: "gearshape") }
                }
            }
            .sheet(isPresented: $showSettings) { SettingsSheet() }
            .refreshable { await model.refresh() }
        }
        .onChange(of: model.composeRequest) { composerFocused = true }
    }

    private func scrollDown(_ proxy: ScrollViewProxy, animated: Bool = true) {
        if animated {
            withAnimation(.easeOut(duration: 0.2)) { proxy.scrollTo("bottom", anchor: .bottom) }
        } else {
            proxy.scrollTo("bottom", anchor: .bottom)
        }
    }
}

private struct StatusBar: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        if model.connecting || !model.macOnline {
            HStack(spacing: 6) {
                if model.connecting {
                    ProgressView().controlSize(.small)
                    Text("Connexion au Mac…")
                } else {
                    Image(systemName: "desktopcomputer.trianglebadge.exclamationmark")
                    Text("Mac hors ligne")
                }
            }
            .font(.footnote)
            .foregroundStyle(.secondary)
            .frame(maxWidth: .infinity)
            .padding(.vertical, 6)
            .background(.bar)
        }
    }
}

private struct ConversationMenu: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        Menu {
            Button {
                model.follow(nil)
            } label: {
                if model.followsActive {
                    Label("Suivre la conversation active", systemImage: "checkmark")
                } else {
                    Text("Suivre la conversation active")
                }
            }
            Button {
                Task { await model.newConversation() }
            } label: {
                Label("Nouvelle conversation", systemImage: "plus")
            }
            Divider()
            ForEach(sortedConversations) { info in
                Button {
                    model.follow(info.id)
                } label: {
                    if model.tracked == info.id {
                        Label(label(for: info), systemImage: "checkmark")
                    } else {
                        Text(label(for: info))
                    }
                }
            }
        } label: {
            VStack(spacing: 0) {
                HStack(spacing: 4) {
                    Text(model.conversation?.title ?? "Claake Remote")
                        .font(.headline)
                        .lineLimit(1)
                    Image(systemName: "chevron.down")
                        .font(.caption2.bold())
                }
                if let workspace = model.overview?.workspaceName, !workspace.isEmpty {
                    Text(workspace)
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
            }
            .foregroundStyle(.primary)
        }
    }

    private var sortedConversations: [ConversationInfo] {
        Array((model.overview?.conversations ?? []).sorted { $0.updatedAt > $1.updatedAt }.prefix(30))
    }

    private func label(for info: ConversationInfo) -> String {
        let running = model.overview?.activeTurns[info.id] != nil ? "● " : ""
        return running + info.title + (info.isRLM ? " · RLM" : "")
    }
}

private struct EmptyState: View {
    var body: some View {
        VStack(spacing: 8) {
            Image(systemName: "bubble.left.and.text.bubble.right")
                .font(.system(size: 30))
                .foregroundStyle(.secondary)
            Text("Rien pour l'instant. Écris un prompt pour démarrer.")
                .font(.subheadline)
                .foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity)
        .padding(.top, 80)
    }
}

private struct MessageRow: View {
    let line: ChatLine

    var body: some View {
        switch line.role {
        case .user:
            HStack {
                Spacer(minLength: 48)
                Text(line.text)
                    .padding(.horizontal, 14)
                    .padding(.vertical, 10)
                    .background(Color.accentColor.opacity(0.15), in: RoundedRectangle(cornerRadius: 18, style: .continuous))
                    .textSelection(.enabled)
            }
        case .assistant:
            VStack(alignment: .leading, spacing: 6) {
                if !line.tools.isEmpty {
                    ToolSummary(tools: line.tools)
                }
                if !line.text.isEmpty {
                    MarkdownText(line.text)
                }
            }
        }
    }
}

private struct ToolSummary: View {
    let tools: [String]

    var body: some View {
        let counts = Dictionary(tools.map { ($0, 1) }, uniquingKeysWith: +)
        let names = counts.sorted { $0.value > $1.value }.prefix(4)
            .map { $0.value > 1 ? "\($0.key) ×\($0.value)" : $0.key }
            .joined(separator: ", ")
        Label(names, systemImage: "wrench.and.screwdriver")
            .font(.caption)
            .foregroundStyle(.secondary)
            .lineLimit(1)
    }
}

private struct LiveRow: View {
    let live: LiveTurn

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                ProgressView().controlSize(.small)
                Text(live.waitingLabel ?? live.activity)
                    .font(.footnote.weight(.medium))
                    .foregroundStyle(live.waitingLabel == nil ? Color.secondary : Color.orange)
                if let started = live.startedAt {
                    Text(started, style: .timer)
                        .font(.footnote.monospacedDigit())
                        .foregroundStyle(.tertiary)
                }
            }
            if !live.text.isEmpty {
                MarkdownText(live.text)
            }
        }
    }
}

private struct MarkdownText: View {
    let text: String

    init(_ text: String) { self.text = text }

    var body: some View {
        Text(Self.render(text))
            .textSelection(.enabled)
            .frame(maxWidth: .infinity, alignment: .leading)
    }

    static func render(_ text: String) -> AttributedString {
        let options = AttributedString.MarkdownParsingOptions(interpretedSyntax: .inlineOnlyPreservingWhitespace)
        return (try? AttributedString(markdown: text, options: options)) ?? AttributedString(text)
    }
}

private struct Composer: View {
    @EnvironmentObject var model: AppModel
    @Binding var draft: String
    var focused: FocusState<Bool>.Binding

    private var canSend: Bool {
        model.macOnline && model.conversation != nil && !model.isRunning && !model.sending
            && !draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    var body: some View {
        HStack(alignment: .bottom, spacing: 8) {
            TextField(model.isRunning ? "Le Mac travaille…" : "Écris un prompt…", text: $draft, axis: .vertical)
                .lineLimit(1...6)
                .focused(focused)
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
                .background(Color(.secondarySystemBackground), in: RoundedRectangle(cornerRadius: 20, style: .continuous))
            if model.isRunning {
                Button {
                    Task { await model.cancelTurn() }
                } label: {
                    Image(systemName: "stop.fill")
                        .font(.system(size: 15, weight: .bold))
                        .frame(width: 40, height: 40)
                        .background(Color.red.opacity(0.15), in: Circle())
                        .foregroundStyle(.red)
                }
                .accessibilityLabel("Arrêter le tour")
            } else {
                Button {
                    let text = draft
                    Task {
                        if await model.send(text) { draft = "" }
                    }
                } label: {
                    Group {
                        if model.sending {
                            ProgressView().tint(.white)
                        } else {
                            Image(systemName: "arrow.up").font(.system(size: 16, weight: .bold))
                        }
                    }
                    .frame(width: 40, height: 40)
                    .background(canSend ? Color.accentColor : Color.gray.opacity(0.35), in: Circle())
                    .foregroundStyle(.white)
                }
                .disabled(!canSend)
                .accessibilityLabel("Envoyer")
            }
        }
        .padding(.horizontal)
        .padding(.vertical, 8)
        .background(.bar)
    }
}

private struct SettingsSheet: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.dismiss) private var dismiss
    @State private var confirmForget = false

    var body: some View {
        NavigationStack {
            Form {
                Section("Mac") {
                    LabeledContent("État", value: model.macOnline ? "En ligne" : "Hors ligne")
                    if let pairing = model.pairing {
                        LabeledContent("Appareil", value: pairing.deviceName)
                        LabeledContent("Relais") {
                            Text(pairing.socketUrl).font(.footnote.monospaced()).lineLimit(1)
                        }
                    }
                }
                Section {
                    Text("Ajoute le widget : appui long sur l'écran d'accueil → Modifier → Ajouter un widget → Claake Remote. Il suit la même conversation que l'app.")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                    Text("Avec Siri : « Envoie un prompt à Claake Remote ».")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                } header: {
                    Text("Widget")
                }
                Section {
                    Button("Délier ce téléphone", role: .destructive) { confirmForget = true }
                } footer: {
                    Text("Retire-le aussi de la liste des appareils sur le Mac.")
                }
            }
            .navigationTitle("Réglages")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("OK") { dismiss() } }
            }
            .confirmationDialog("Délier ce téléphone ?", isPresented: $confirmForget, titleVisibility: .visible) {
                Button("Délier", role: .destructive) {
                    model.forget()
                    dismiss()
                }
            }
        }
    }
}

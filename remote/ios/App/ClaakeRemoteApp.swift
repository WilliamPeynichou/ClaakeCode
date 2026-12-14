import AppIntents
import SwiftUI

@main
struct ClaakeRemoteApp: App {
    @StateObject private var model: AppModel
    @Environment(\.scenePhase) private var scenePhase

    @MainActor
    init() {
        _model = StateObject(wrappedValue: AppModel.shared)
    }

    var body: some Scene {
        WindowGroup {
            RootView()
                .environmentObject(model)
                .onOpenURL { model.handle(url: $0) }
                // onChange misses the launch phase on some iOS versions; start() is idempotent.
                .task { model.scenePhaseChanged(.active) }
        }
        .onChange(of: scenePhase) { _, phase in
            model.scenePhaseChanged(phase)
        }
    }
}

struct RootView: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        Group {
            if model.pairing == nil {
                PairingView()
            } else {
                ConversationView()
            }
        }
        .alert(
            "Claake Remote",
            isPresented: Binding(get: { model.error != nil }, set: { if !$0 { model.error = nil } }),
            actions: { Button("OK", role: .cancel) {} },
            message: { Text(model.error ?? "") }
        )
    }
}

// MARK: - Siri and Shortcuts

/// "Envoie un prompt à Claake Remote": Siri asks for the text and sends it to the followed conversation.
struct SendPromptIntent: AppIntent {
    static var title: LocalizedStringResource = "Envoyer un prompt au Mac"
    static var description = IntentDescription("Envoie un message à la conversation suivie dans Claake Code.")

    @Parameter(title: "Prompt", requestValueDialog: "Qu'est-ce que tu veux demander à ton Mac ?")
    var prompt: String

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog {
        let title = try await AppModel.shared.sendFromIntent(prompt)
        return .result(dialog: "Envoyé dans « \(title) ».")
    }
}

struct ClaakeShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: SendPromptIntent(),
            phrases: [
                "Envoie un prompt à \(.applicationName)",
                "Demande à \(.applicationName)",
            ],
            shortTitle: "Prompter le Mac",
            systemImageName: "square.and.pencil"
        )
    }
}

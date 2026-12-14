import SwiftUI
import UIKit

struct PairingView: View {
    @EnvironmentObject private var model: AppModel
    @State private var code = ""
    @State private var relay = RemoteConfig.defaultRelay
    @State private var busy = false
    @State private var showRelay = false

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    VStack(alignment: .leading, spacing: 8) {
                        Image(systemName: "desktopcomputer.and.arrow.down")
                            .font(.system(size: 34))
                            .foregroundStyle(.tint)
                        Text("Relie ton Mac")
                            .font(.title2.bold())
                        Text("Dans Claake Code sur le Mac, ouvre Remote et lance un appairage. Tape le code affiché, ou colle le lien d'appairage.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    .padding(.vertical, 6)
                }

                Section("Code d'appairage") {
                    TextField("123456 ou lien d'appairage", text: $code)
                        .keyboardType(.asciiCapable)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .font(.title3.monospacedDigit())
                    Button {
                        if let pasted = UIPasteboard.general.string { code = pasted }
                    } label: {
                        Label("Coller", systemImage: "doc.on.clipboard")
                    }
                }

                Section {
                    DisclosureGroup("Relais", isExpanded: $showRelay) {
                        TextField("wss://…/ws", text: $relay)
                            .keyboardType(.URL)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .font(.footnote.monospaced())
                    }
                }

                Section {
                    Button {
                        busy = true
                        Task {
                            await model.pair(input: code, relay: relay)
                            busy = false
                        }
                    } label: {
                        HStack {
                            Spacer()
                            if busy { ProgressView() } else { Text("Relier").bold() }
                            Spacer()
                        }
                    }
                    .disabled(busy || code.trimmingCharacters(in: .whitespaces).isEmpty)
                } footer: {
                    Text("Le téléphone apparaît comme un nouvel appareil sur le Mac, à côté de l'app web. Tout reste chiffré de bout en bout.")
                }
            }
            .navigationTitle("Claake Remote")
        }
    }
}

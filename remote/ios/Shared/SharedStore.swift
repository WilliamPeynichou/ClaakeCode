import Foundation
import Security

enum RemoteConfig {
    static let defaultRelay = "wss://claake-remote.claakecode.workers.dev/ws"
    static let widgetKind = "ClaakeRemoteWidget"
    static let urlScheme = "claakeremote"

    /// Set from `APP_GROUP` in project.yml (Info.plist key `ClaakeAppGroup`) so app and widget agree.
    static var appGroup: String {
        Bundle.main.object(forInfoDictionaryKey: "ClaakeAppGroup") as? String ?? "group.com.claakecode.remote"
    }

    static var defaults: UserDefaults {
        UserDefaults(suiteName: appGroup) ?? .standard
    }
}

/// What the Mac grants at pairing (`Session` in protocol/client.ts), plus the relay this phone dials.
struct Pairing: Codable, Sendable {
    var pcId: String
    var relayUrl: String
    var deviceId: String
    var deviceName: String
    var deviceToken: String
    var deviceSecret: String
    /// WebSocket URL this phone connects to (the Mac's `relayUrl` may be its HTTP form).
    var socketUrl: String
}

/// The pairing secrets live in the keychain, shared with the widget through the app group.
enum PairingStore {
    private static let service = "claake.remote.pairing"
    private static let account = "default"

    private static var baseQuery: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecAttrAccessGroup as String: RemoteConfig.appGroup,
        ]
    }

    static func load() -> Pairing? {
        var query = baseQuery
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var item: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &item) == errSecSuccess,
              let data = item as? Data else { return nil }
        return try? JSONDecoder().decode(Pairing.self, from: data)
    }

    static func save(_ pairing: Pairing) throws {
        let data = try JSONEncoder().encode(pairing)
        SecItemDelete(baseQuery as CFDictionary)
        var query = baseQuery
        query[kSecValueData as String] = data
        // The widget refreshes while the phone is locked.
        query[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        let status = SecItemAdd(query as CFDictionary, nil)
        guard status == errSecSuccess else {
            throw RemoteError.refused("Impossible d'enregistrer l'appairage (\(status)).")
        }
    }

    static func clear() {
        SecItemDelete(baseQuery as CFDictionary)
    }
}

/// Preferences shared with the widget.
enum TrackedConversation {
    private static let key = "claake.remote.trackedConversation"

    /// The conversation the user picked in the app; nil follows the running or latest one.
    static var id: String? {
        get { RemoteConfig.defaults.string(forKey: key) }
        set { RemoteConfig.defaults.set(newValue, forKey: key) }
    }
}

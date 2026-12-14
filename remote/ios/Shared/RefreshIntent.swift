import AppIntents
import WidgetKit

/// The widget's refresh button. WidgetKit reloads the timeline once `perform` returns,
/// and the timeline provider fetches a fresh snapshot.
struct RefreshWidgetIntent: AppIntent {
    static var title: LocalizedStringResource = "Actualiser Claake Remote"
    static var isDiscoverable = false

    func perform() async throws -> some IntentResult {
        // Make the provider fetch even if the app wrote a snapshot moments ago.
        if var snapshot = SnapshotStore.load() {
            snapshot.fromApp = false
            SnapshotStore.save(snapshot)
        }
        return .result()
    }
}

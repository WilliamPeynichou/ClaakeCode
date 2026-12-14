# Claake Remote pour iPhone (app native + widget)

Petite app SwiftUI qui sert de support au widget d'écran d'accueil. Elle parle le même protocole chiffré que la PWA (`../app/src/protocol/`) : appairage ECDH P-256, puis AES-256-GCM par appareil, via le même relais. Rien ne change côté Mac ni côté relais.

- **Widget** (petit, moyen, grand, écran verrouillé) : titre de la conversation suivie, état (en cours avec chrono, en attente d'un accord, terminé, erreur, Mac hors ligne), activité en cours, fin de la réponse. Le bouton ↻ actualise, et « Écrire un prompt… » ouvre l'app avec le champ de saisie prêt.
- **App** : suit la conversation en direct, envoie un prompt, arrête un tour, change de conversation ou en crée une.
- **Siri / Raccourcis** : « Envoie un prompt à Claake Remote » dicte et envoie sans ouvrir l'app.

## Construire

Il faut un Mac avec Xcode 15+ et un iPhone sous iOS 17+.

```sh
brew install xcodegen
cd remote/ios
# Dans project.yml : BUNDLE_PREFIX = un identifiant à toi (ex. com.tonnom.claakeremote), DEVELOPMENT_TEAM = ton Team ID
xcodegen
open ClaakeRemote.xcodeproj
```

Choisis ton iPhone comme cible, puis Run. Le widget lit l'appairage de l'app par un groupe d'app (`group.<BUNDLE_PREFIX>`), créé par la signature automatique. Les équipes personnelles gratuites n'ont en général pas droit aux groupes d'app : il faut alors un compte Apple Developer payant. Si Xcode accepte quand même avec un compte gratuit, il faut réinstaller l'app tous les 7 jours.

## Appairer

1. Sur le Mac : Claake Code → Remote → lancer un appairage.
2. Dans l'app : tape le code, ou colle le lien d'appairage (`https://…/?code=…`). Le relais par défaut est celui de `DEFAULT_RELAY_WS_URL` (`src-tauri/src/remote.rs`) et se change sous « Relais ».
3. L'iPhone apparaît comme un nouvel appareil sur le Mac (« … · widget »), à côté de la PWA. Les deux restent utilisables.
4. Ajoute le widget : appui long sur l'écran d'accueil → Modifier → Ajouter un widget → Claake Remote.

## Fonctionnement

- Le jeton et la clé de l'appareil sont dans le trousseau, partagés avec le widget par le groupe d'app (accessibles après le premier déverrouillage, pour que le widget se rafraîchisse téléphone verrouillé).
- App ouverte : une socket reste ouverte, et chaque événement met à jour le widget (au plus toutes les 3 s).
- App fermée : le widget ouvre lui-même une connexion courte (`bootstrap`, `load_conversation`, `replay_active_turn_events`), puis la referme. iOS décide de la cadence : environ toutes les 2 min pendant un tour et 15 min sinon, dans la limite de son budget quotidien. ↻ force une mise à jour.
- Le relais ne garde qu'une socket par appareil. Si le widget se connecte pendant que l'app est ouverte, l'app reprend la main 3 s plus tard (code 4000).
- Conversation suivie : celle choisie dans l'app, sinon celle qui a un tour en cours, sinon la plus récente.
- Les accords d'outils et les questions se règlent sur le Mac, comme dans la PWA.

## Fichiers

- `project.yml` : projet XcodeGen (app + extension widget, groupe d'app, schéma d'URL `claakeremote://`).
- `Shared/` : code commun à l'app et au widget. `RemoteCrypto.swift` (CryptoKit), `RemoteClient.swift` (WebSocket, commandes chiffrées, appairage), `RemoteModel.swift` (lecture des conversations et des événements), `WidgetSnapshot.swift` (ce qu'affiche le widget, récupération ponctuelle), `SharedStore.swift` (trousseau, préférences partagées), `RefreshIntent.swift`.
- `App/` : `AppModel.swift` (connexion en direct), écrans `PairingView.swift` et `ConversationView.swift`, `ClaakeRemoteApp.swift` (entrée, intent Siri).
- `Widget/ClaakeRemoteWidget.swift` : fournisseur de timeline et vues.

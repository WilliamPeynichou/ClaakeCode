# Claake Taff — plan de travail et de reprise

Claake Taff est une deuxième interface de Claake Code, pour les personnes qui ne codent pas (profs, coachs,
administrations, particuliers). Même application, même moteur, un bouton Code / Taff en haut de la fenêtre.
**Ce fichier suffit pour reprendre le travail. Mettre à jour le tableau à chaque fusion.**

## Branches

`main` ← `project/taff` (intégration) ← `work/taff-<tranche>` (une branche par fonctionnalité)

1. Partir de `project/taff`, travailler dans un worktree `/tmp/claake-wt/taff-<tranche>`.
2. Tests verts sur la branche, puis fusion `--no-ff` dans `project/taff`.
3. Quand toutes les tranches de la v1 sont fusionnées : série complète sur `project/taff`, essai de l'app réelle,
   puis fusion dans `main` **avec l'accord de William**. Rien n'est poussé ni publié sans son accord.

## État

| Tranche | Branche | Contenu | État |
|---|---|---|---|
| Socle | `work/taff-shell` | Bouton Code/Taff, projets, conversations, chat simple, prompt de Claaky | fusionné |
| Mémoire | `work/taff-memory` | Onglet Mémoire du projet, mémoire personnelle | fusionné |
| Documents | `work/taff-documents` | Onglets Documents et Créations, import, aperçu, cartes dans le chat | fusionné |
| Bureautique | `work/taff-office` | Lire et créer Word, Excel, PDF en Rust, sans Python installé | fusionné |
| Sécurité | `work/taff-safety` | Isolation entre projets, accords avant les actions sensibles | fusionné |
| Applications | `work/taff-apps` | Catalogue MCP simple, connexion, accès par projet | fusionné |
| Méthodes | `work/taff-methods` | Façons de faire réutilisables, modèles par métier | fusionné |
| Automatisations | `work/taff-automations` | Demandes planifiées, rattrapage, plafond | fusionné |

Série complète verte le 22 décembre 2026 sur `cc9de83` : types, 113 tests unitaires, 771 tests Rust, clippy, 84 e2e.
**Prochaine étape : l'essai de la vraie app par William, puis son accord avant `main`.**

À publier avec Taff (choix de William) : la compaction de Sonnet 5.5 et 5.6 dans les chats RLM. Correctif `517636ba`, branche
locale `claake/sonnet-thinking-off` du moteur (`/tmp/claake-audit/prime`), 313 tests verts, ni poussé ni épinglé, pas encore vu
dans un vrai chat. L'app d'essai contient encore le moteur de la 0.7.4.

## Version 0.7.5 (décision de William, 22 décembre 2026)

La 0.7.5 contient Taff et la correction du contexte : compactage pendant une longue tâche RLM, jauge à la vraie taille, compactage
des Sonnet 5.5 et 5.6, seuil automatique à 900 000 au lieu de 128 000 (choix de William, qui compacte lui-même vers 500 000), et
bouton Compact dans les chats RLM. Pas de commande `/compact` (sa demande). Moteur épinglé dans `scripts/prepare-prime-sidecar.mjs`
et poussé sur le fork. William a donné son accord pour publier. Le serveur de partage passe en ligne avant,
sur le compte Cloudflare de la version téléphone et avec son autorisation.

## Version 0.7.6 (lot de correction demandé par William, 23 décembre 2026)

Fiabilité seulement, pas de grande nouveauté : isolement des commandes de Taff, résumés RLM qui voient les résultats et gardent
les mots de l'utilisateur, cache d'une heure pour la session principale, mémoire visible, connexions des applications,
rappels, discussions, voix, réglages courts dans Taff, écran de secours. Détail dans `.github/release-notes/v0.7.6.md`.
Moteur : branche `claake/hour-cache` du fork. Publiée le 23 décembre 2026 avec son accord.

Reste à essayer pour de vrai : cache d'une heure sur l'abonnement (lire `cacheRead` après une pause de six minutes), fichiers
ouverts dans Word et Excel, connexion d'une application, automatisation à l'heure prévue.

## Version 0.8.0 (plan approuvé par William, 23 décembre 2026)

Taff utilisable par quelqu'un qui ne code pas : premier lancement guidé, exemples par métier, PowerPoint, modification des fichiers
existants sans casser la mise en page, retour à une version d'avant, Python livré avec l'app. Et la mesure RLM contre classique :
huit longues tâches, comparaison par paires, arrêt sur la jauge de cinq heures. Détail dans `.github/release-notes/v0.8.0.md`.
Ajouté à sa demande : Party dans Taff, couleurs et formes de Claake Code, petits personnages. Publiée le 24 décembre 2026.

Trouvé par l'essai de la vraie app (`tests/app/`) : les outils de documents, de recherche et de rappels n'arrivaient pas à l'IA en
0.7.5 et 0.7.6. À faire ensuite : garder les cartes de fichiers sous chaque réponse passée, chemins `\\?\` de Windows pour
`git worktree` (Factory, tickets, Party), palette du téléphone, compagnon Claaky au premier lancement de Taff.

Reportés après la 0.8.0 (choix de William) : la mesure elle-même, les corrections qu'elle montrera et sa page publique, puis les
cinq essais avec des personnes qui ne codent pas (`docs/essai-taff.md`). Reportés jusqu'à son Mac M5 : signature Apple et Windows,
Google sans clé, Microsoft.

## Version 0.8.1 (demande de William, 24 décembre 2026)

Compaction pendant les pauses : un chat RLM de plus de 300 000 tokens, calme depuis deux minutes après une réponse, est résumé tout
seul. Seuil calculé sur ses propres conversations (90 compactions) : à 300 000, de 5 à 12 % de quota de plus que le minimum ; à
500 000, un tiers de plus ; à 900 000, environ le double. En plein travail, le moteur attend toujours 900 000. Réglage dans Outils.

## Version 0.9.0 (demande de William, 26 décembre 2026)

IA locale dans le chat, Taff et le chat RLM : analyse de l'ordinateur, téléchargement d'un modèle, longueur de conversation, essai de
vitesse. Deux moteurs, décision de William du 27 décembre (« gardons les 2, mais intégrons les 2 directement dans la 0.9.0 ») : celui
que Claake livre (llama.cpp, rien à installer) et Ollama pour ceux qui l'ont déjà. Les modèles conseillés changent dans
`local-models.json`, sans nouvelle version. Détails, choix et limites : `docs/ia-locale.md`. Reporté jusqu'à son Mac M5 : juger les gros modèles, et réduire
ce que le moteur RLM garde après une compaction, pour les conversations plus courtes que 128 000 tokens.

## Demande de William du 22 décembre 2026 (une tâche à la fois, sans sous-agent)

| # | Demande | État |
|---|---|---|
| 1 | Listes de conversations et de projets identiques à Claake Code | fait, `067f96f` |
| 2 | Applications : Gmail et tout ce qui est possible | fait : 43 applications, clé Google à créer une fois |
| 3 | Artefacts à partager : une page créée par Claaky, avec un lien | fait dans l'app ; serveur `remote/pages` à mettre en ligne avec l'accord de William |
| 4 | Taff sur mobile, et mise à jour de l'app mobile (`remote/`) | fait : onglet Taff, accords depuis le téléphone, palette vert noisette ; à mettre en ligne avec l'accord de William |
| 5 | Envoyer un message de Claaky dans une discussion commune avec un collègue (Party) | fait : page Discussions, invitation par lien, réponse possible depuis un navigateur ; même serveur à mettre en ligne que le point 3 |
| 6 | Voix adaptée à Taff | fait : panneau de conversation, réponse lue dès la première phrase, meilleure voix installée, réglages |
| 7 | L'équivalent de ChatGPT Dots et de Claude Duet (« diet » dans son message), mobile et ordinateur | fait sur ordinateur, avec alerte sur le téléphone ; l'écran mobile vient avec le point 4 |
| 8 | Section « Ingénieur research » : agent de recherche sur l'IA et le logiciel | fait : troisième mode « Recherche » |

**Dots / Duet, en bref** : une seule conversation continue (texte ou voix), un point du matin tiré des applications connectées,
une vérification toutes les quelques heures, une notification seulement si ça compte, des tâches de fond, et un accord avant
toute action sensible. Chez eux l'agent tourne sur un ordinateur dans le cloud ; chez nous, sur l'ordinateur de l'utilisateur.

**Applications, faits vérifiés le 22 décembre 2026** (inscription automatique testée avec l'adresse de retour de l'app) :

- Google a des serveurs officiels (`gmailmcp`, `calendarmcp`, `drivemcp`, `docsmcp`, `sheetsmcp`, `slidesmcp`, `tasksmcp`,
  `classroommcp` sur `googleapis.com/mcp/v1`). Ils exigent un identifiant OAuth « Desktop app ». Le mode personnel de la console
  Google n'accepte que le compte de son créateur, sans validation. Pour tout le monde : validation de l'app par Google.
- Refusent notre app : Dropbox (partenaires seulement), Gamma, Figma, Strava. Demandent un identifiant enregistré chez eux :
  Slack, Asana, Box, HubSpot, GitHub, Microsoft 365.
- Google Classroom : réservé à un programme de test de Google, aucun outil sans inscription.
- monday.com renvoie un secret à l'inscription : l'app le garde et le renvoie maintenant. Pas essayé avec un vrai compte.
- Avant une publication, vérifier que toutes les applications ouvrent encore leur page de connexion :
  `cargo test -p claakecode-app --lib every_catalogue -- --ignored`.
- Pour que tout le monde ait Gmail sans créer de clé : faire valider l'app par Google, puis compiler avec
  `CLAAKE_GOOGLE_CLIENT_ID` et `CLAAKE_GOOGLE_CLIENT_SECRET`.

**Pages et liens.** Une page est un fichier `.html` de `Creations/`, montré dans un cadre isolé (`claake-page:`, règles dans
`CONTENT_POLICY`) : ses scripts tournent, mais ni réseau, ni fichiers, ni accès à l'app. Le lien contient la clé après `#`, le
serveur ne garde que du contenu chiffré, un an, 8 Mo au maximum. Vérifié avec une page hostile dans Chromium et WebKit.
Mise en ligne, une seule fois : dans `remote/`, `npx wrangler kv namespace create FILES -c pages/wrangler.toml`, mettre l'id dans
`pages/wrangler.toml`, puis `npm run deploy:pages`. Tests : `node --test test/pages.test.mjs`. **À voir dans la vraie app** :
l'affichage d'une page, car le cadre isolé n'existe pas dans les tests e2e.

**Recherche.** Un sujet est un projet dont `.claake.json` porte `kind: "research"` ; `Recherche/` sert aux questions rapides.
`spaces::kind_of` décide du prompt (`research::PROMPT`) et des outils. `search_papers` réunit arXiv et Semantic Scholar sans clé ;
`read_paper` donne d'abord la liste des sections, puis seulement celles demandées, et note la source dans `.sources.json`.
Essai réel : `cargo test -p claakecode-app --lib research:: -- --ignored --nocapture`.

**Claaky, l'assistant.** Dossier `Claaky/`, une seule conversation, réglages dans `.claaky.json`. Un regard (`Look`) est une
conversation jetable (`src-tauri/src/taff/alone.rs`) où toute action est refusée d'office ; `companion::tell` n'ajoute à la
grande conversation que ce qui compte. Il répond `RIEN` sinon. Rien n'est actif tant que l'utilisateur ne l'a pas choisi.
Au plus 6 regards par jour, plus le point du matin. L'alerte envoyée au téléphone ne contient rien de privé, car le relais peut la
lire. L'outil `plan_request` crée un rappel ou une automatisation depuis n'importe quelle conversation, avec accord.
**À voir dans la vraie app** : un point du matin réel avec un agenda connecté, et la pastille sur l'icône.

**Discussions.** La Party de Claake Code demande un compte GitHub et un dépôt : elle reste pour les développeurs. Dans Taff, une
discussion s'ouvre par un lien `…/s/<id>#<clé>&<nom>`. Le serveur (`remote/pages/room.ts`, un Durable Object par discussion) garde
500 messages chiffrés qu'il ne peut pas lire, et efface tout après 180 jours sans message. `src-tauri/src/taff/rooms.rs` garde une
connexion par discussion ; `remote/pages/public/room.html` est la page du collègue sans Claake. Essai réel des deux côtés : test
ignoré `two_people_talk_then_the_owner_closes`, comme pour les pages.

**Voix.** Taff utilise le mode vocal de Claake Code (`useVoiceMode`) avec sa propre consigne (`TALK_NOTE` dans `voice.rs`) : la partie
parlée vient en premier, et chaque phrase est lue dès qu'elle est prête. `src/taff/talk/TalkDock.tsx` remplace la zone de texte
pendant qu'on parle. Corrigé en même temps : `useSpaceChat.send` décalait ses paramètres d'un cran, donc la voix n'était jamais
signalée au moteur et la demande partait avec l'option « contexte d'un million ». **À écouter dans la vraie app** : le délai avant
la première phrase, la voix choisie, et la pause de 1,3 seconde.

**Mobile.** L'onglet Taff (`remote/app/src/screens/TaffTab.tsx`) reçoit tout d'une commande, `taff_home`. Un espace de Taff est
accepté comme projet même s'il n'est pas ouvert sur l'ordinateur. Les accords se donnent maintenant depuis le téléphone, aussi pour
Claake Code. Une création s'ouvre par son lien chiffré : il faut donc que `remote/pages` soit en ligne. Essayer sans ordinateur :
`remote/test/fake-pc.mjs` connaît Taff. Mise en ligne : `npm run deploy` dans `remote/`. Un ordinateur en 0.7.4 affiche « Mets Claake
à jour sur ton ordinateur » dans cet onglet.
Trois tests de `remote/test/ticket-events.test.mjs` échouent depuis la 0.7.4 au moins (notifications des tickets), sans lien avec Taff.

**Tours sans personne devant l'écran.** `TurnCancel::set_unattended` : questions et accords refusés d'office, et seulement la
lecture (`reads_only_here`, outils d'application déclarés en lecture seule). Un e-mail piégé ne peut donc ni ouvrir une adresse, ni
lancer une commande, ni écrire. En conversation normale, la page web demandée par un message piégé reste possible : seule la
consigne du prompt et la présence de l'utilisateur protègent.

Les huit points sont faits, dans l'ordre 1, 2, 3, 8, 7, 5, 6, 4.

Plus tard : page Aujourd'hui, versions des créations, réunions enregistrées, recherche globale, modèles locaux, réglages réduits
à l'essentiel, RLM dans Taff, boîte mail par IMAP (Orange, Free, académies) sans validation de Google.

## Architecture : tranches verticales

Une tranche possède ses données, ses règles, ses écrans, ses textes et ses tests. Elle ne lit pas l'intérieur d'une autre.

| Couche | Emplacement |
|---|---|
| Règles, fichiers, tests rapides (sans Tauri) | `crates/claakecode-taff/src/<tranche>.rs` |
| Commandes Tauri fines | `src-tauri/src/taff/<tranche>.rs`, déclarées dans `src-tauri/src/lib.rs` |
| Écrans, `api.ts`, `text.ts` (fr/en), CSS | `src/taff/<tranche>/` |
| Tests e2e | `tests/e2e/taff/<tranche>.e2e.ts`, avec `openTaff` de `taffMock.ts` |

Points d'accroche communs, une ligne par tranche :

- `src/taff/slices.ts` : `PROJECT_TABS` (onglets d'un projet) et `APP_PAGES` (pages de la barre latérale).
- `src-tauri/src/taff/mod.rs` : `system_prompt` assemble les sections envoyées à l'agent.
- `SimpleChat` dans `src/components/chat/ChatPane.tsx` : seul lien entre le chat partagé et Taff.

## Données

```text
~/Claake Taff/
  Conversations/            conversations sans projet
  Projets/<nom>/            .claake.json (id, titre, date), AGENTS.md (mémoire), Documents/, Creations/
  Archives/                 projets archivés, jamais supprimés par l'app
```

Les conversations restent dans la base SQLite, rangées par chemin de dossier. Un projet renommé garde donc son dossier.

## Décisions

- **Tout ce qui décide est en Rust.** L'affichage reste en React : le chat, la voix et les réglages existants sont en
  React, et les réécrire en Rust (Leptos, Dioxus) doublerait l'interface sans rien apporter à l'utilisateur.
- **Chat classique, pas RLM, dans la v1.** Le RLM tourne en « confiance locale », hors du bac à sable. C'est trop
  risqué pour ce public. À revoir quand le moteur Prime saura rester dans un dossier.
- **Pas de compaction suivie d'une relance automatique** : dans Taff, le résumé du chat ne renvoie pas de message.
- Code reste monté derrière Taff : terminaux et fichiers non enregistrés survivent au changement de mode.
- Direction artistique « vert noisette » : seulement par les variables CSS de `src/taff/taff.css`.

## À prouver avant toute distribution

- **Bac à sable de Taff** : prouvé le 23 décembre 2026 par de vraies tentatives de sortie, sur macOS 15 et 26 et sur Ubuntu 22.04.
  `.github/workflows/isolation.yml` les refait sur Mac. Ubuntu 24.04 refuse `bwrap` : chaque commande y demande un accord.
- **Vraie app** : créer un projet, demander un petit calcul en Python, joindre un document, voir l'aperçu d'un PDF, supprimer
  un document et le retrouver dans la corbeille.
- **Bureautique** : ouvrir dans Word, Excel et Aperçu un fichier créé par Claaky (seul LibreOffice a été essayé).
- **Automatisations** : en laisser une se déclencher à l'heure prévue.

Limites connues : un serveur MCP installé sur l'ordinateur tourne hors du bac à sable (l'accord est sa seule limite).
Un PDF créé par Claaky ne contient que les lettres d'Europe de l'Ouest (les autres deviennent `?`, et Claaky le dit). Un CSV est écrit
avec `;`, comme l'attend Excel en français. L'aperçu d'un PDF passe par un `blob:` : une page web nommée `.pdf` ne peut pas s'exécuter.

## Vérifier

- `cargo test -p claakecode-taff` (quelques secondes), puis `cargo test --workspace --locked`.
- `npx tsx --test src/taff/*/*.test.ts src/lib/*.test.ts`, `npx tsc --noEmit`, `npx e2e run --grep Taff`.
- Avec le harnais RLM : `tb.checks([...], repo=...)`. Les branches partagent le dossier `target` : faire
  `touch src-tauri/src/lib.rs crates/*/src/lib.rs` avant de lancer Rust, sinon de vieux fichiers faussent le résultat.

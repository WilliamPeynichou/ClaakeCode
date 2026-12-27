# IA locale

Des modèles qui tournent sur l'ordinateur de l'utilisateur, avec [Ollama](https://ollama.com). Claake n'en contient aucun : il fournit la connexion, l'analyse de l'ordinateur, le réglage et la mesure.

## Où c'est

| Fichier | Rôle |
| --- | --- |
| `crates/claakecode-ollama/src/server.rs` | API propre d'Ollama : modèles installés, téléchargement, préparation, mesure, suppression |
| `crates/claakecode-ollama/src/provider.rs` | chat de Claake Code et de Taff, au même format qu'OpenRouter |
| `crates/claakecode-ollama/src/machine.rs` | puce, mémoire, carte graphique, place libre |
| `crates/claakecode-ollama/src/suggested.rs`, `local-models.json` | modèles conseillés |
| `src-tauri/src/local_ai.rs` | commandes `local_ai*`, liste des modèles choisis (réglage `local_models`) |
| `crates/claakecode-app/src/prime.rs` (`declare_local_models`) | déclaration au moteur RLM, qui appelle Ollama lui-même |
| `src/components/LocalAiSettingsSection.tsx`, `src/lib/localAi.ts` | Réglages › IA locale, dans Claake Code et dans Taff |

## Ce qui est décidé, et pourquoi

- **Une variante par modèle.** Ollama ouvre souvent 4 000 tokens seulement et laisse tomber le reste sans rien dire (mesuré : 2 050 tokens lus sur 8 027, réponse fausse, aucune erreur). Son API de chat n'a pas de champ pour ça. Claake crée donc `claake/<modèle>` avec `num_ctx`. La variante ne contient que ce réglage et n'est jamais montrée.
- **Jamais de coupure silencieuse.** Le fournisseur refuse une conversation qui, avec la place de la réponse, dépasse la fenêtre. Le chat classique et Taff, qui ne se compactent pas seuls avec un modèle en ligne, le font avec un modèle local.
- **Un modèle qui tourne en rond est arrêté.** Un petit modèle perdu écrit parfois les mêmes mots sans fin (vu avec `llama3.2:1b`, dès le premier message). Quand les 4 000 derniers caractères sont un même morceau répété dix fois ou plus, le fournisseur coupe et le dit ; le modèle ne relit pas ce texte ensuite. Le chat RLM, lui, passe par son moteur et n'a pas cette protection.
- **Jamais de départ en ligne.** Si un modèle local disparaît, l'app ne le remplace pas par un modèle en ligne (`fallbackModelEntry`). Les modèles « cloud » d'Ollama, joignables par la même adresse, sont masqués et refusés.
- **Outils obligatoires.** Un modèle qui ne sait pas appeler d'outils, ou qui retient moins de 16 000 tokens, n'est pas proposé : tout Claake passe par les outils.
- **RLM à partir de 128 000 tokens.** Le moteur part d'environ 15 000 tokens, en garde 20 000 après chaque compaction et réserve 24 000 : plus court, il passerait son temps à compacter.
- **Le modèle reste chargé 30 minutes** après un message. Sinon Ollama le décharge après 5 minutes et relit toute la conversation.
- **Réflexion coupée au départ** : elle ralentit beaucoup un modèle local. Elle se rallume dans le choix habituel.
- **Pas d'Ollama dans l'installeur** : 243 Mo sur Mac, 2,1 Go sur Windows.
- **La mesure fait foi.** L'analyse de l'ordinateur donne une première idée ; le bouton « Tester » pose deux vraies questions et mesure la lecture, l'écriture, l'usage d'un outil et la part du modèle sur la carte graphique.

## Conseiller un modèle

Ajouter une entrée à `local-models.json` sur `main`. Les apps lisent ce fichier à l'ouverture de l'écran, sans nouvelle version. Il est séparé de `models.json`, qu'une version déjà installée refuserait en entier.

```json
{ "name": "qwen3.5:9b", "label": "Qwen 3.5 9B", "downloadBytes": 6600000000, "memoryBytes": 10700000000, "uses": ["questions", "documents"] }
```

`memoryBytes` : ce que montre « Tester » avec une conversation assez longue pour ces usages. `uses` : `questions`, `documents`, `code`. Ne conseiller qu'un modèle essayé.

## Tester

- `cargo test -p claakecode-ollama` : contre un Ollama joué.
- `CLAAKECODE_OLLAMA_MODEL=llama3.2 cargo test -p claakecode-ollama --test real -- --ignored --nocapture` : contre un vrai, déjà lancé.
- `.github/workflows/local-ai.yml` : un vrai Ollama et un très petit modèle, sur Linux, Mac et Windows.
- `tests/app/local.mjs` (dans `app.yml`) : la vraie app, sans aucun compte, du téléchargement à la réponse du chat RLM.
- `CLAAKECODE_OLLAMA_URL` remplace l'adresse d'Ollama.

## Limites connues

- Qualité et vitesse des gros modèles jamais vues ici : elles demandent une machine puissante.
- Une carte graphique mal reconnue ne change que le conseil de départ ; la mesure montre ce qu'Ollama fait vraiment.
- Un sous-agent réglé sur un modèle en ligne reste en ligne, même lancé par une conversation locale.

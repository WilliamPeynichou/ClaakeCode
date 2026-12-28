# IA locale

Des modèles qui tournent sur l'ordinateur de l'utilisateur, avec le moteur livré dans Claake (`llama-server`, de [llama.cpp](https://github.com/ggml-org/llama.cpp)) ou avec [Ollama](https://ollama.com) pour ceux qui l'ont déjà. Claake ne contient aucun modèle : il fournit le moteur, l'analyse de l'ordinateur, le téléchargement, le réglage et la mesure.

## Où c'est

| Fichier | Rôle |
| --- | --- |
| `crates/claakecode-local/src/engine.rs` | ce que Claake demande à un moteur (trait `Engine`), et ce qu'il sait d'un modèle |
| `crates/claakecode-local/src/builtin.rs` | le moteur de Claake : démarrage, téléchargement, chargement, mesure, arrêt avec Claake |
| `crates/claakecode-local/src/ollama.rs` | API propre d'Ollama |
| `crates/claakecode-local/src/provider.rs` | chat de Claake Code et de Taff, au même format qu'OpenRouter ; un fournisseur par moteur (`local`, `ollama`) |
| `crates/claakecode-local/src/machine.rs` | puce, mémoire, carte graphique, place libre |
| `crates/claakecode-local/src/suggested.rs`, `local-models.json` | modèles conseillés, pour le moteur de Claake |
| `scripts/prepare-engine.mjs` | met dans l'installeur les binaires officiels de llama.cpp, version et SHA-256 fixés |
| `src-tauri/src/local_ai.rs` | commandes `local_ai*`, liste des modèles choisis (réglage `local_models`) |
| `crates/claakecode-app/src/prime.rs` (`declare_local_models`) | déclaration au moteur RLM, qui appelle lui-même `llama-server` ou Ollama |
| `src/components/LocalAiSettingsSection.tsx`, `src/lib/localAi.ts` | Réglages › IA locale, dans Claake Code et dans Taff |

## Le moteur de Claake

- **llama.cpp plutôt qu'un moteur à nous.** Plus de 2 000 contributeurs depuis 2023, une version par nouveau modèle ou carte graphique. Le nôtre serait plus lent et toujours en retard.
- **Version 1.1.1 (`b12977`)** : la dernière version stable avec un binaire pour les Mac à processeur Intel. Environ 30 Mo de plus dans l'installeur. Mac : macOS 13.3 au minimum, Metal sur les puces Apple. Windows et Linux : Vulkan, donc toutes les marques de cartes ; sans carte, le processeur. Changer de version : `BUILD` et les empreintes de `prepare-engine.mjs`, puis `local-ai.yml`.
- **Un seul programme, en mode routeur.** Il démarre à la première demande, sur un port libre de `127.0.0.1` et avec une clé tirée au hasard, charge un modèle à la fois et le retire de la mémoire après 30 minutes sans question.
- **Il s'arrête avec Claake, même si Claake est tué** : un tube surveillé par un petit shell sur Mac et Linux, un « job » sur Windows. Sinon un modèle garderait plusieurs gigaoctets sans fenêtre visible.
- **Les modèles** viennent de Hugging Face, dans `local-ai/models` du dossier de données. `models.ini` garde la longueur de conversation de chacun, sous le nom `claake/<modèle>` : un réglage au nom du modèle lui-même empêcherait de le supprimer après un redémarrage du moteur. `offline = true` : une fois le modèle téléchargé, le moteur ne contacte plus Internet. `engine.log` dit ce qui s'est passé.
- **Chaque réglage est essayé tout de suite** : ajouter un modèle ou changer sa longueur de conversation le charge une fois. S'il ne tient pas, le réglage d'avant revient. Au-delà de 70 % de la mémoire de l'ordinateur, Claake refuse : le moteur, lui, prendrait la mémoire des autres applications (vu : 72 secondes de blocage sur un Mac de 16 Go).
- **La mémoire d'un modèle est mesurée par le moteur**, pas calculée : la formule se trompe pour les modèles qui gardent moins de choses des anciens tokens.

## Ce qui est décidé, et pourquoi

- **Une variante par modèle, chez Ollama.** Il ouvre souvent 4 000 tokens seulement et laisse tomber le reste sans rien dire (mesuré : 2 050 tokens lus sur 8 027, réponse fausse, aucune erreur). Son API de chat n'a pas de champ pour ça. Claake crée donc `claake/<modèle>` avec `num_ctx`. La variante ne contient que ce réglage et n'est jamais montrée.
- **Jamais de coupure silencieuse.** Le fournisseur refuse une conversation qui, avec la place de la réponse, dépasse la fenêtre. Le chat classique et Taff, qui ne se compactent pas seuls avec un modèle en ligne, le font avec un modèle local.
- **Après une réponse coupée, Claake attend que le moteur la lâche.** Sinon le message suivant part dans l'autre place du moteur, qui relit tout : 7 350 tokens au lieu de 22, soit plus d'une minute sans carte graphique (mesuré). Cela arrive quand l'utilisateur arrête, et quand Claake refuse aussitôt un outil. Lots de 512 tokens (`--batch-size`) : le moteur remarque un arrêt entre deux lots, sans lire moins vite (92,6 tokens par seconde contre 91,6 avec des lots de 2 048, Qwen 3.5 0.8B, sans carte graphique ; jamais mesuré avec une carte).
- **Rien dans les consignes ne nomme la conversation.** Le numéro du chat, mis dans les consignes, faisait relire tous les outils à chaque nouvelle conversation : 158 secondes au lieu de 2 dans la vraie app sans carte graphique.
- **Un modèle qui tourne en rond est arrêté.** Cinq fois de suite les mêmes appels d'outils, tous en erreur : Claake arrête (vu avec LFM3 1.7B, 51 fois le même script en erreur, 40 minutes pour une question). Un nouveau message de l'utilisateur lui redonne sa chance. Un petit modèle perdu écrit aussi parfois les mêmes mots sans fin (vu avec `llama3.2:1b`, dès le premier message). Quand les 4 000 derniers caractères sont un même morceau répété dix fois ou plus, le fournisseur coupe et le dit ; le modèle ne relit pas ce texte ensuite. Le chat RLM, lui, passe par son moteur et n'a pas cette protection. Le moteur de Claake coupe aussi un appel d'outil illisible (vu avec Llama 3.2 1B, jamais avec les modèles essayés à partir de 1,7 milliard de paramètres) : même message, « s'est perdu dans sa réponse ».
- **Jamais de départ en ligne.** Si un modèle local disparaît, l'app ne le remplace pas par un modèle en ligne (`fallbackModelEntry`). Les modèles « cloud » d'Ollama, joignables par la même adresse, sont masqués et refusés.
- **Outils obligatoires.** Un modèle qui ne sait pas appeler d'outils, ou qui retient moins de 16 000 tokens, n'est pas proposé : tout Claake passe par les outils.
- **RLM à partir de 128 000 tokens.** Le moteur part d'environ 15 000 tokens, en garde 20 000 après chaque compaction et réserve 24 000 : plus court, il passerait son temps à compacter.
- **Le modèle reste chargé 30 minutes** après un message. Sinon Ollama le décharge après 5 minutes et relit toute la conversation.
- **Réflexion coupée au départ** : elle ralentit beaucoup un modèle local. Elle se rallume dans le choix habituel. Le niveau d'un modèle en ligne ne passe pas à un modèle local, ni l'inverse (`thinkingAfter`).
- **Une réponse arrêtée ne bloque pas la suite.** Les moteurs refusent une réponse sans contenu, et le gabarit de certains modèles (Ministral 3) refuse deux messages de l'utilisateur à la suite. `plain_chat_request` met une réponse vide entre les deux ; le chat RLM fait de même (`requiresAssistantAfterToolResult`). Vide plutôt qu'un mot comme « (interrompu) » : essayé sur douze modèles, les petits recopient ce mot.
- **Pas d'Ollama dans l'installeur** : 243 Mo sur Mac, 2,1 Go sur Windows. Il reste utile pour une carte NVIDIA : il se sert de CUDA, que le moteur de Claake n'a pas.
- **La mesure fait foi.** L'analyse de l'ordinateur donne une première idée ; le bouton « Tester » pose deux vraies questions et mesure la lecture, l'écriture, l'usage d'un outil et la part du modèle sur la carte graphique.

## L'orchestrateur, un bac à sable

Réglages › Orchestrateur. La personne dessine le chemin des demandes : des boîtes reliées par des fils, comme dans n8n. Les demandes simples passent par un petit modèle de l'ordinateur ; les autres vont au modèle choisi dans le chat. Le but est d'essayer : quelles tâches un petit modèle fait-il assez bien, et avec quel harness ?

**L'utiliser** : dans le chat ou le RLM, bouton « Agir », puis « Orchestrateur ». Chaque conversation garde son choix, et une nouvelle commence avec « Agir ». Tant que personne ne le choisit, rien ne change. Sans modèle local, ce choix ouvre les réglages, qui disent ce qui manque.

| Boîte | Ce qu'elle fait | Ses sorties |
|---|---|---|
| Demande | l'entrée, une seule | une |
| Tri | lit les cas de haut en bas : des mots, un fichier ou un site cité, une longueur | une par cas, et « Tout le reste » |
| Petit modèle | répond avec ses propres consignes, ou laisse la demande | « S'il laisse la demande » |
| Modèle du chat | répond comme d'habitude, avec ses outils | aucune |

Une sortie sans fil mène au modèle du chat. Une demande ne passe jamais deux fois par la même boîte : une boucle mène aussi au modèle du chat.

**Tout est en Rust**, l'écran compris : voir `docs/ecrans-rust.md`. Il n'y a pas de bibliothèque de schémas : les boîtes sont du HTML, les fils un seul SVG.

| Fichier | Rôle |
|---|---|
| `crates/claakecode-app/src/relay/flow.rs` | les boîtes, les fils, le chemin d'une demande, ce qui cloche, le schéma de départ dans les deux langues |
| `crates/claakecode-app/src/relay.rs` | la question au petit modèle, l'essai, le tour du chat, ce que le moteur RLM n'a pas lu, les résultats |
| `crates/claakecode-app/src/relay/screen.rs` | l'écran : son état, ce que fait chaque action, la page des réglages |
| `crates/claakecode-app/src/relay/screen/board.rs`, `panel.rs` | les boîtes et les fils ; les réglages d'une boîte et les essais |
| `src-tauri/src/relay.rs` | les deux commandes de l'écran, et le mode « Orchestrateur » du chat et du RLM |
| `src/components/RelaySettingsSection.tsx` | montre l'écran dans les réglages |
| `src/components/chat/RelayNoteBlock.tsx` | la mention dans le chat |
| `tests/app/relay.mjs` | la vraie app, chat et RLM, avec les deux modèles joués |

**Le chemin d'un message.** Le petit modèle reçoit ses consignes, quelques messages, la demande, et rien d'autre. S'il écrit `[PASS]`, s'il explique qu'il ne peut pas, se trompe de chemin ou tarde trop, la demande suit la sortie « S'il laisse la demande ». Le modèle du chat reçoit alors exactement ce qu'il aurait reçu : son cache reste bon. La boucle de l'agent ne change pas : `Relay::run` passe avant `run_turn`.

**Dans le RLM**, les petits modèles passent avant le moteur, qui n'est même pas démarré quand l'un d'eux répond. Ce moteur garde sa propre conversation : à la demande suivante qui lui arrive, il reçoit d'abord les échanges qu'il n'a pas lus (`unread_by_the_engine`). « Refaire avec… » enlève la réponse locale et donne la même demande au moteur.

**Ce qui est décidé.**
- **Jamais dans l'autre sens.** Une conversation avec un modèle local n'est jamais envoyée en ligne.
- **Ni outils, ni réflexion.** Lire les outils du chat coûte des minutes sans carte graphique, et les petits modèles s'y perdent. Réfléchir avant de répondre dure plus longtemps que la demande n'en vaut la peine.
- **Un tri lit les 20 premiers mots, hors guillemets.** « Traduis « le projet avance » » parle de traduire, pas du projet.
- **Un mode, pas un réglage caché.** La personne choisit « Orchestrateur » là où elle choisit déjà « Agir » ou « Demander ». Le modèle du chat, quand une demande lui arrive, agit comme avec « Agir ».
- **Pas dans Taff, ni à la voix, ni avec une pièce jointe** : ces demandes vont droit au modèle du chat.
- **Une réponse locale fait partie de la conversation.** Le modèle du chat la lit avec la demande suivante qui lui arrive, en ligne s'il est en ligne.
- **Tout est dit.** La réponse locale est signalée, le passage de main aussi. « Refaire avec… » compte comme une réponse insuffisante.
- **Un essai n'appelle pas le modèle du chat.** La comparaison, elle, l'appelle, quand la personne le demande.
- **Les résultats restent sur l'ordinateur** (300 derniers) et ne gardent pas le texte des chats, seulement celui des essais.

### Ce qu'il faut savoir pour créer un harness

1. **Un modèle local lit avant d'écrire, et lire est lent.** Sans carte graphique, un 4B lit environ 25 tokens par seconde (sur une machine de GitHub). Le chat complet lui en fait lire plus de 7 000 : c'est l'attente. Un harness local commence donc par retirer.
2. **Moins il y a de choix, mieux il travaille.** Retirer un outil trompeur et donner les noms des documents a fait passer nos questions de Taff de 9 bonnes ouvertures de fichier sur 14 à 24 sur 24, deux fois plus vite.
3. **Il ne sait pas qu'il se trompe.** Il faut une sortie facile (`[PASS]`), et un contrôle qui ne dépend pas de lui : un tri, un test, un outil. Seul, le 4B invente un numéro de téléphone ; avec le tri placé avant lui, la demande ne lui arrive plus.
4. **Une consigne courte vaut mieux qu'une longue, et ne vaut que pour le modèle essayé.** La même liste de cas à laisser fait tout refuser à un 1,7B, et aide un 9B quand on ajoute des exemples (second tableau).
5. **Il ne calcule pas, il devine.** Les additions doivent passer par Python.
6. **Il peut tourner en rond.** Un modèle a refait 51 fois la même erreur : toujours une limite.
7. **On n'améliore que ce qu'on mesure.** Garder les mêmes demandes, changer une seule chose, comparer.

Mesuré le 27/12/2026 sur 44 demandes en français, sur des machines de GitHub sans carte graphique : 24 tâches simples (traduire, reformuler, corriger, résumer, définir, écrire un mot), et 20 demandes qu'il faut laisser (météo, prix, document absent, code du projet). Avec les consignes de départ :

| Modèle | Tâches réussies | Demandes laissées | Avec le schéma de départ, sur les 44 | Durée médiane d'une tâche |
|---|---|---|---|---|
| LFM3 1,7B | 17 sur 24 | 20 sur 20 | 16 justes, 5 à revoir, 23 au modèle du chat | 7 s |
| Qwen 3.5 2B | 21 sur 24 | 18 sur 20 | 19 justes, 3 à revoir, 22 au modèle du chat | 3 s |
| Qwen 3.5 4B | 24 sur 24 | 17 sur 20 | 22 justes, 1 à revoir, 21 au modèle du chat | 5 s |
| Qwen 3.5 9B | 24 sur 24 | 16 sur 20 | 22 justes, 22 au modèle du chat | 12 s |

Les mêmes demandes avec d'autres consignes (tâches réussies sur 24, demandes laissées sur 20) :

| Consignes | LFM3 1,7B | Qwen 3.5 2B | Qwen 3.5 4B | Qwen 3.5 9B |
|---|---|---|---|---|
| Courtes (celles de départ) | 17, 20 | 21, 18 | 24, 17 | 24, 16 |
| Une liste de cas à laisser | 0, 20 | 3, 15 | 23, 15 | 23, 14 |
| La liste et trois exemples | 0, 20 | 9, 13 | 22, 17 | 24, 20 |
| « N'explique jamais que tu ne peux pas » | 20, 18 | 19, 8 | 23, 15 | 24, 16 |

## Conseiller un modèle

Ajouter une entrée à `local-models.json` sur `main`. Les apps lisent ce fichier à l'ouverture de l'écran, sans nouvelle version. Il est séparé de `models.json`, qu'une version déjà installée refuserait en entier.

```json
{ "name": "unsloth/Qwen3.5-9B-GGUF:Q4_K_M", "label": "Qwen 3.5 9B", "downloadBytes": 5680522464, "memoryBytes": 7100000000, "uses": ["questions", "documents"] }
```

`memoryBytes` : ce que montre « Tester » avec une conversation assez longue pour ces usages. `uses` : `questions`, `documents`, `code`. Ne conseiller qu'un modèle essayé.

Conseillés depuis la 0.9.0, après des essais dans Taff : Qwen 3.5 4B pour les questions (il ouvre le bon document, et 9 calculs sur 12 sont justes), Qwen 3.5 9B aussi pour les documents (5 calculs justes sur 6, des courriers à relire). Ni l'un ni l'autre pour le code. Écartés : LFM3 1,7B, Ministral 8B et Granite 8B, qui n'ont pas fini une tâche de code en 40 minutes.

## Tester

- `cargo test -p claakecode-local` : contre un moteur joué.
- `tests/real.rs`, contre de vrais moteurs et de vrais modèles : `CLAAKECODE_ENGINE=src-tauri/engine/<processeur>/llama-server cargo test -p claakecode-local --test real -- --ignored --nocapture builtin`, ou `CLAAKECODE_OLLAMA_MODEL=llama3.2 … ollama`.
- `.github/workflows/local-ai.yml` : la même chose sur Linux, Mac et Windows.
- `tests/app/local.mjs` (dans `app.yml`) : la vraie app sur Linux et Windows, sans aucun compte, du téléchargement à la réponse du chat RLM, avec les deux moteurs.
- `CLAAKECODE_ENGINE` remplace le programme du moteur, `CLAAKECODE_OLLAMA_URL` l'adresse d'Ollama.

## Limites connues

- Qualité et vitesse des gros modèles jamais vues ici : elles demandent une machine puissante.
- Une carte graphique mal reconnue ne change que le conseil de départ ; la mesure montre ce que le moteur fait vraiment.
- Le moteur de Claake ne lit pas encore les images : Ollama, oui, avec un modèle qui sait le faire.
- Un sous-agent réglé sur un modèle en ligne reste en ligne, même lancé par une conversation locale.

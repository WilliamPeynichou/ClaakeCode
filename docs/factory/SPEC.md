# Factory Python — spécification v0

Statut : à implémenter. Branche : `plan/factory-python`. Prompt d'implémentation : [`PROMPT.md`](PROMPT.md).

## 1. But

Le dev relit l'**intention** (une spec courte et les tests d'acceptation) et l'**architecture** (des règles exécutables). Il ne relit pas le code. Un code est accepté quand des gardes déterministes passent, jamais parce qu'un modèle dit qu'il a fini.

La factory s'adresse à un dev, qu'il travaille seul ou en équipe. La politique de qualité est versionnée dans le dépôt. Seul, le dev la règle comme il veut ; en équipe, elle devient le standard partagé, et la CI exécute exactement les mêmes gardes.

## 2. Principes non négociables

1. **Python pilote, le modèle exécute.** Une machine à états Python enchaîne les étapes. Les modèles ne sont appelés (`rlm.spawn`) que pour les étapes qui demandent de l'écriture ou du jugement : spec, tests, code, relecture.
2. **« Fini » est un booléen Python.** Seule `verify()` décide. Aucune fonction de l'API ne permet au modèle de déclarer un run terminé (à l'inverse de `goal.complete()` dans Prime).
3. **Le contrat est figé.** Au gel, on enregistre l'empreinte SHA-256 des fichiers de l'oracle : tests d'acceptation, `.claake/factory.toml`, et les fichiers de config listés dans `[contract].frozen`. Une modification après le gel fait échouer la garde `contract`. Un avenant n'est accepté qu'après validation humaine.
4. **Le test est rouge d'abord, et pour la bonne raison.** Au gel, les tests d'acceptation doivent échouer à cause du code manquant, pas parce qu'ils sont cassés (voir §6.2).
5. **Celui qui vérifie n'a pas écrit.** La relecture se fait dans un enfant neuf qui ne voit que la spec, le diff et le verdict des gardes. Le modèle de relecture est configurable, idéalement d'une autre famille.
6. **Aucun markdown d'instruction.** Les consignes envoyées aux enfants sont des constantes Python courtes, versionnées et testées (`prompts.py`). Le `SKILL.md`, exigé par la découverte des skills de Prime, ne contient que le frontmatter et les signatures de l'API, sans procédure.
7. **L'état est persistant et reprenable.** Il vit en mémoire dans le kernel et il est réécrit dans `.claake/factory/runs/<id>/state.json` à chaque transition, par écriture atomique (fichier temporaire puis `rename`). Après un redémarrage du kernel, `factory.resume(id)` reprend le run.
8. **Une seule source de vérité.** `verify()` s'appelle aussi en ligne de commande (`python -m factory verify --json`) pour la CI. Ce chemin n'importe jamais `rlm`.
9. **Bibliothèque standard uniquement**, Python ≥ 3.11 : `tomllib`, `hashlib`, `subprocess`, `xml.etree`, `json`, `dataclasses`, `asyncio`. Les outils de vérification (pytest, pyright, vitest…) sont ceux du projet cible et sont appelés via les commandes de la politique.

## 3. Où ça vit dans Claake Code

| Élément | Emplacement |
|---|---|
| Skill Prime Python `factory` | `src-tauri/prime-skills/factory/` : `SKILL.md`, `pyproject.toml`, `src/factory/`, `tests/` |
| Installation | Au démarrage du sidecar, Claake Code copie la skill dans `<data_root>/agent/skills/factory` (portée user de Prime, `PRIME_AGENT_CODING_AGENT_DIR`). La copie est atomique et ne se refait que si l'empreinte du dossier a changé. Point d'accroche : `crates/claakecode-app/src/prime.rs` (`Sidecar::start` / `data_root`) et `src-tauri/tauri.conf.json` (ressources). |
| Exécution | Chat RLM uniquement. Chaque conversation RLM a déjà son worktree isolé (`src-tauri/src/rlm.rs`, `git::create_rlm_worktree`). La factory travaille dans ce worktree. |
| Politique du projet | `.claake/factory.toml`, versionné dans le dépôt cible |
| Traces des runs | `.claake/factory/runs/<id>/`, ignoré par git (la factory ajoute la ligne au `.gitignore` local du worktree si elle manque) |
| Moteur Rust `run_engine.rs` | **Inchangé.** Il continue de servir au chat classique. Aucune fusion en v0. |

## 4. Politique du projet : `.claake/factory.toml`

```toml
version = 1

[contract]
# Fichiers des tests d'acceptation écrits par la factory et figés au gel.
acceptance_globs = ["tests/acceptance/**"]
# Commande qui lance UNIQUEMENT les tests d'acceptation et écrit un rapport JUnit XML.
acceptance_cmd = "uv run pytest tests/acceptance -q --junitxml={junit}"
# Autres fichiers de l'oracle, figés au gel en plus des tests et de ce fichier.
frozen = [".importlinter", "pyrightconfig.json"]

[[guard]]
name = "tests"          # suite complète : rien de ce qui passait ne doit casser
run = "uv run pytest -q"
timeout = 600

[[guard]]
name = "types"
run = "uv run pyright"
timeout = 300

[[guard]]
name = "architecture"
run = "uv run lint-imports"
timeout = 120

[[guard]]
name = "lint"
run = "uv run ruff check ."
timeout = 120

[budget]
max_attempts = 4        # tentatives d'implémentation avant escalade
max_review_rounds = 2   # allers-retours relecture → implémentation

[models]                # sélecteurs exacts provider/model ; vides = modèle de la session
spec = ""
implement = ""
review = ""             # recommandé : une autre famille que implement
```

Règles :
- `{junit}` est remplacé par un chemin dans le dossier du run. Le rapport JUnit est le seul moyen de lire un résultat de test : pas de parsing de sortie console. pytest (`--junitxml`), vitest (`--reporter=junit --outputFile`), jest (jest-junit) et cargo-nextest le produisent tous.
- Une garde, c'est une commande, un timeout (1 à 900 s) et un nom unique. Elle passe si le code de sortie vaut 0. La sortie est conservée en entier dans le run ; seules les 4 000 dernières lignes repartent vers l'enfant.
- Une politique invalide (clé inconnue, garde sans `run`, timeout hors bornes, `version` ≠ 1) arrête tout avec un message clair. Aucune valeur par défaut silencieuse.
- **Confiance :** la politique exécute des commandes venues du dépôt. Au premier run sur un workspace, et à chaque changement de son empreinte, la factory s'arrête en `awaiting_policy_approval` et montre les commandes. C'est le même principe que le `graph.json` approuvé une fois (v0.2.8).

## 5. Machine à états

```
            ┌──────────── amend ────────────┐
            ▼                               │
start ─► SPEC ─► awaiting_spec_approval ────┤
                       │ approve            │
                       ▼                    │
                   CONTRACT ─► garde red ─► awaiting_contract_approval
                                                  │ approve → gel (empreintes)
                                                  ▼
                            ┌──────────────► IMPLEMENT ◄─────────────┐
                            │  verify() échoue,  │ verify() passe     │
                            └─ tentative < max ──┘                    │
                                                 ▼                    │
                                              REVIEW ── constat bloquant, tour < max
                                                 │ approuvé
                                                 ▼
                                             INTEGRATE ─► DONE

Sorties de côté : ESCALATED (budget épuisé, sortie d'enfant invalide deux fois, ambiguïté)
                  ABORTED (factory.abort)
```

| État | Exécutant | Ce qui se passe | Garde de sortie |
|---|---|---|---|
| SPEC | enfant `spec` | À partir de l'intention et d'une lecture du dépôt, écrit `spec.json` : objectif, comportements observables, hors périmètre, questions ouvertes. | JSON valide selon le schéma. S'il reste des questions ouvertes, on passe en `awaiting_spec_approval` avec les questions. |
| awaiting_spec_approval | humain | Lit la spec. `approve` ou `amend(texte)`. | — |
| CONTRACT | enfant `contract` | Écrit les tests d'acceptation dans `acceptance_globs`, un ou plusieurs par comportement de la spec. | Fichiers uniquement sous `acceptance_globs` (sinon refus), puis **garde red** (§6.2). |
| awaiting_contract_approval | humain | Lit les tests. `approve` déclenche le gel : empreintes de l'oracle et nombre de cas de test. | — |
| IMPLEMENT | enfant `implement` | Écrit le code de production. Au retour, Python appelle `verify()`. En cas d'échec, l'enfant suivant reçoit les raisons. | `verify()` ok. Sinon tentative +1, et au-delà de `max_attempts` → ESCALATED. |
| REVIEW | enfant `review`, neuf | Reçoit la spec, `git diff <base>...HEAD` et le verdict. Écrit `review.json` : `approve` (bool) et `findings` (`file`, `line`, `severity` ∈ blocking/minor, `reason`). | Arbre git identique avant et après (le relecteur ne modifie rien). Un constat `blocking` renvoie en IMPLEMENT avec ses findings, dans la limite de `max_review_rounds`. |
| INTEGRATE | Python | `verify()` une dernière fois, commit sur la branche du worktree (`feat:` ou `fix:` + intention), écriture de `proof.json`. **Jamais de push.** | Commit créé, arbre propre. |

Mode `bug` : SPEC devient « reproduire » (comportement attendu contre comportement observé) et le contrat est un test qui reproduit le bug. Le reste est identique.

### 5.1 Validation humaine

Le kernel n'a pas de canal de confirmation hors du modèle : en v0, le modèle racine relaie la réponse du dev et appelle `approve(run, human_reply=...)`. La réponse est enregistrée mot pour mot dans `state.json`. **Cette approbation peut être forgée par le modèle racine.** C'est une limite connue de la v0, écrite dans `proof.json` (`approval_channel: "chat"`). Correctif v1 : un bouton Claake (carte de run dans l'espace RLM) qui écrit l'approbation hors de portée du kernel. Voir §11.

## 6. Gardes

### 6.1 `verify(run=None) -> Verdict`

Ordre d'exécution (on s'arrête à la première garde rouge pour économiser du temps ; `--all` force tout) :
1. `policy` : la politique est valide et son empreinte est approuvée.
2. `contract` (si run gelé) : empreintes de l'oracle inchangées, et aucun fichier de l'oracle dans `git diff --name-only <base>`.
3. `acceptance` (si run gelé) : `acceptance_cmd` passe, le JUnit ne contient que des succès, et le nombre de cas est égal à celui du gel (aucun test supprimé ni ignoré : `skipped` compte comme un échec).
4. chaque `[[guard]]`, dans l'ordre du fichier.

`Verdict` : `ok: bool` et `results: list[GuardResult]`, avec pour chacun `name`, `ok`, `duration_s`, `exit_code`, `summary` (queue de sortie tronquée) et `log_path`.

### 6.2 Garde red (au gel uniquement)

`acceptance_cmd` doit échouer, et le JUnit doit montrer :
- au moins un cas de test ;
- aucun cas en succès ;
- chaque échec est une `failure` d'assertion, ou une `error` dont le type est `ImportError`, `ModuleNotFoundError`, `AttributeError`, `NameError` ou `NotImplementedError` (code manquant) ;
- aucune erreur de collecte ou de syntaxe (`SyntaxError`, ou un fichier sans cas de test).

En cas d'échec, l'enfant `contract` est relancé avec les raisons (même budget que IMPLEMENT).

## 7. Enfants

- Lancés par `rlm.spawn(prompt, name=f"factory-{run_id}-{step}-{n}", model=policy.models[step] or None)` et attendus par `rlm.collect(handle, timeout_ms=...)`.
- Un enfant **rend son résultat dans un fichier JSON du dossier du run** (`spec.json`, `review.json`…), jamais dans sa réponse texte (`answer_preview` est tronqué). Python valide le fichier avec un schéma écrit à la main (dataclasses + vérification de types). Un fichier absent ou invalide compte comme une tentative ratée ; deux d'affilée → ESCALATED.
- Les prompts sont des constantes de `factory/prompts.py`, une par rôle, de moins de 40 lignes chacune. Ils disent le rôle, les entrées (chemins), les interdits (ne pas toucher l'oracle, ne pas commiter, ne pas pousser) et le format de sortie exact. Les données variables (spec, raisons d'échec, diff) sont passées par fichiers référencés dans le prompt, pas collées dans le texte.
- Un enfant de relecture ne reçoit jamais la transcription de l'enfant d'implémentation.
- Python ne fait confiance à aucune affirmation d'un enfant : après chaque enfant, il relit le disque et git.

## 8. API dans le kernel

```python
run = await factory.start("ajoute l'export CSV des factures")           # mode="feature" par défaut
run = await factory.start("le total TTC arrondit mal", mode="bug")
factory.show(run)                    # ce qui attend le dev : spec, tests ou questions
await factory.approve(run, human_reply="ok")
await factory.amend(run, "séparateur ; et en-têtes en français")       # rejoue l'étape courante
await factory.advance(run)           # avance jusqu'à la prochaine validation humaine, DONE ou ESCALATED
factory.status(run)                  # état, tentatives, dernier verdict
factory.verify()                     # gardes seules, sans run
factory.runs()                       # runs du worktree
await factory.resume(run_id)         # après redémarrage du kernel
await factory.abort(run)
```

Toutes les fonctions renvoient des dataclasses gelées. Aucune ne renvoie de texte libre destiné à être réinterprété.

CLI (pour la CI et le terminal, sans `rlm`) :

```
python -m factory verify [--policy .claake/factory.toml] [--all] [--json]
python -m factory policy-check
```

Codes de sortie : 0 vert, 1 garde rouge, 2 politique invalide ou erreur d'usage.

## 9. `proof.json`

`run_id`, `mode`, `intent`, `spec_sha256`, `oracle` (chemins et empreintes), `acceptance_cases`, `attempts`, `review_rounds`, `models` (par étape), `final_verdict`, `review` (approve + findings), `commit`, `base`, `approval_channel`, `human_replies`, `started_at`, `finished_at`. C'est ce que porte une pull request en équipe.

## 10. Lots de livraison

| Lot | Contenu | Fini quand |
|---|---|---|
| L0 | Vérifications sur le vrai sidecar (§11, questions 2 à 4). Aucun code de production. | Réponses écrites dans `docs/factory/L0.md`, avec la décision pour chaque point. |
| L1 | Noyau pur : chargement et validation de la politique, empreintes, exécuteur de gardes, parseur JUnit, garde red, `verify()`, CLI. | Tests unitaires verts sur des dépôts git temporaires (Python et JUnit factices). |
| L2 | Machine à états, persistance atomique, `resume`, budgets, protocole `Spawner` avec un faux spawner scripté. | Tests de toutes les transitions, y compris ESCALATED, falsification de l'oracle, relecteur qui modifie un fichier, reprise après crash simulé. |
| L3 | Adaptateur Prime (`rlm.spawn` / `rlm.collect`), `prompts.py`, API du kernel, `SKILL.md` minimal. | Un run complet en mode feature sur un petit dépôt Python d'exemple, dans un vrai chat RLM. |
| L4 | Intégration Claake : ressource Tauri, copie au démarrage du sidecar avec test Rust, tests de la factory dans `ci.yml`, ligne dans la carte d'`AGENTS.md`. | `cargo test` et la CI verts. |
| L5 | Essai sur ce dépôt : le même ticket traité par `/fix-bug` et par `factory.start(mode="bug")`, comparé avec le duel de `HarnessDuel` / bench. | Tableau comparatif (réussite, coût, durée) dans `docs/factory/L5.md`. |

Tests de la factory : `unittest` de la bibliothèque standard, comme `nouveau-projet` et `factory-finances` (`python3 -m unittest discover -s tests`). Aucun appel réseau, aucun modèle.

## 11. Questions ouvertes

1. **Canal d'approbation** (§5.1). Recommandation : chat en v0, bouton Claake en v1.
2. **Installation des skills Python par Prime.** Vérifier comment `detect_python_skill` installe le package dans `PRIME_AGENT_KERNEL_VENV` (au démarrage de session ? à la demande ?) et si une skill de portée user suffit.
3. **Répertoire de travail des enfants.** Vérifier qu'un enfant lancé par `rlm.spawn` travaille bien dans le worktree du parent. Sinon, le passer explicitement.
4. **PATH des gardes.** `sidecar_env` réduit le `PATH` à uv et `/usr/bin:/bin:/usr/local/bin`. `npx`, `cargo` et les outils sous Homebrew risquent d'être introuvables. À trancher : une clé `[env] path_prepend` dans la politique (approuvée avec elle) ou le PATH de connexion du dev résolu par Claake au démarrage.
5. **Modèles par défaut.** Si `[models]` est vide, tout tourne sur le modèle de la session. Faut-il imposer une famille différente pour `review` dès la v0 ?

## 12. Hors périmètre v0

Score de mutation (ajoutable plus tard comme simple `[[guard]]` sur le diff : mutmut, Stryker, cargo-mutants), tests de propriétés, mode refactor et évolution d'architecture, runs parallèles, registre de plusieurs factories, factories qui s'appellent entre elles, préférences du dev, interface dédiée.

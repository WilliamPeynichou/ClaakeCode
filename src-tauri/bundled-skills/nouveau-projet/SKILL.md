---
name: nouveau-projet
description: Aide à choisir l'architecture d'un nouveau projet (hexagonale, MVC, par features, monorepo, serverless), puis génère le squelette, un AGENTS.md, un garde-fou exécutable (règles + script branché sur les tests) et un skill de projet qui garde l'architecture. À utiliser avec /nouveau-projet ou quand l'utilisateur démarre un projet.
---

# Nouveau projet : choisir l'architecture

Déclencheur : l'utilisateur écrit `/nouveau-projet`, ou demande de démarrer un projet ou de choisir une architecture.
Ne crée aucun fichier avant l'étape 3 (validation). Les fiches sont dans `architectures/` (à côté de ce fichier) : lis seulement celles dont tu as besoin. Le garde-fou exécutable est `scripts/check_architecture.py` et ses règles d'exemple sont dans `rules/<architecture>.json` (même dossier de skill).

## 1. Questions de départ
Pose-les avec l'outil `question`, groupées en une ou deux fois. Si le dossier contient déjà du code, lis-le d'abord (`glob`, `read`) et ne redemande pas ce qui est évident.
1. Type d'app : API, SaaS web, site, app mobile, outil CLI/desktop, autre.
2. Équipe : seul, 2 à 5 personnes, plus.
3. Stack : langage et framework voulus (ou « tu choisis »).
4. Hébergement : serveur/VPS, conteneur, Cloudflare/Vercel/serverless, local seulement.
5. Besoins : authentification, temps réel, mobile (iOS/Android/PWA), base de données, paiements, jobs en arrière-plan.
6. Durée de vie : prototype jetable ou produit qui va grandir.

## 2. Proposition
Choisis avec ce tableau, puis lis la fiche concernée et celle de l'alternative.

| Situation | Proposition | Alternative |
|---|---|---|
| API ou back avec beaucoup de règles métier, produit durable | `hexagonal` | `feature-based` |
| Petite app web classique, CRUD, framework qui impose MVC (Rails, Laravel, Symfony, Django) | `mvc` | `feature-based` |
| SaaS ou app qui grandit avec plusieurs domaines, équipe 2 à 5 | `feature-based` | `hexagonal` |
| Front et back dans le même dépôt, types partagés, mobile/PWA + API | `monorepo` | `feature-based` |
| Peu de trafic ou très variable, événements, hébergement Cloudflare/Vercel/AWS Lambda | `serverless` | `feature-based` |
| Prototype jetable | `mvc` (ou un seul dossier) | `feature-based` |

Présente à l'utilisateur, en français simple :
- **Proposition** : nom, 3 raisons liées à SES réponses, quand l'éviter.
- **Alternative** : nom, pourquoi elle reste possible, ce qu'elle coûte en plus.
- Un schéma de dossiers court.
Demande ensuite de choisir (outil `question`) : proposition, alternative, ou autre chose. Si une réponse change le choix, dis-le.

## 3. Validation
Attends un accord explicite. Reformule le choix final et la stack en deux lignes. Pas de squelette sans « oui ».

## 4. Génération du squelette
Dans le dossier du projet (ne touche à aucun fichier existant sans l'annoncer ; en cas de conflit, demande) :
1. Dossiers et fichiers de départ décrits dans la fiche choisie (« Squelette minimal »). Un exemple de bout en bout (une entité ou feature `example`) pour montrer le chemin complet. Pas de code inutile.
2. Un test qui passe, avec la commande de test de la stack. Lance-le avec `bash` ; corrige jusqu'à ce qu'il passe. Choisis le lanceur de test le plus simple de la stack (ex. TypeScript : `node --test` avec `"type": "module"` ; en mode strip-types, pas de propriétés de constructeur ni d'enum). Si l'outil de la stack manque, dis-le et n'invente pas le résultat.
3. Le garde-fou d'architecture (section suivante), branché sur la commande de test.
4. Une section « Architecture » dans `README.md` : le choix, le schéma, comment lancer les tests et le garde-fou.
5. `AGENTS.md` à la racine (crée-le ou complète-le) avec : le choix et la raison en une phrase ; l'arborescence ; les règles de dépendance (qui peut importer qui) ; les conventions de nommage ; la stratégie de test ; la commande de test ; la commande du garde-fou et ce qu'il ne vérifie pas ; « Si un fichier ne rentre dans aucune couche, demande avant de le placer » ; « Une dérogation s'ajoute dans `exceptions` de `architecture.rules.json` avec une raison, après accord de l'utilisateur ».
6. Le skill de projet (étape 5).

### Garde-fou exécutable
Le script lit des règles déclaratives. Il n'exécute jamais le code du projet, ne suit pas les liens symboliques et ignore `node_modules`, `.git`, `build`, `dist`, `target`, `.venv`, `venv` et `__pycache__`. Il demande Python 3.8 ou plus récent (bibliothèque standard seulement).
1. Copie `scripts/check_architecture.py` du dossier de ce skill vers `tools/check_architecture.py` du projet, sans le modifier.
2. Copie `rules/<architecture>.json` vers `architecture.rules.json` à la racine, puis adapte-le aux fichiers réellement créés :
   - `layers` : globs de chaque couche (`*` reste dans un dossier, `**` traverse les dossiers). Chaque fichier source sous `sourceRoots` doit appartenir à exactement une couche.
   - `allowedDependencies` : pour chaque couche, les couches qu'elle peut importer.
   - `placement` : motifs de nom imposés à une couche (ex. `**/*.entity.*` dans `domain`). En Python, un nom à deux points n'est pas importable : remplace ces motifs par `**/*_entity.py`, `**/*_handler.py`, etc.
   - `allowedExternal` (facultatif) : paquets externes permis par couche ; une couche absente accepte tout, une liste vide n'accepte rien. En Python, ajoute les modules de la bibliothèque standard utilisés (ex. `dataclasses`).
   - `aliases` : chaque alias d'import du projet (`tsconfig` `paths`, paquets du workspace). `"@/": "src/"` couvre un préfixe ; `"@acme/contract": "packages/contract/"` couvre un nom exact. Un alias non déclaré est vu comme un paquet externe : déclare-les tous.
   - `exceptions` : vide au départ. Chaque entrée a `file`, `rule` (`placement`, `dependency`, `external`, `unresolved`, `unclassified`), `target` exact pour les imports, et `reason`.
   - Monorepo : remplace `@example/` par le vrai nom du workspace. Par features : duplique les couches `example-*` pour chaque feature.
3. Branche la commande `python3 tools/check_architecture.py . architecture.rules.json` sur la commande de test native :
   - Node/TypeScript : script `"check:architecture"` dans `package.json`, et `"test": "npm run check:architecture && <lanceur de test>"`.
   - Python : un test `tests/test_architecture_guard.py` qui lance le script avec `sys.executable` et vérifie le code 0.
   - Autre stack : la cible de test habituelle (`Makefile`, `composer.json`...). Si une CI existe déjà, ajoute une étape qui lance la même commande.
4. Codes de sortie : 0 conforme ; 1 violation ou règles invalides ; 2 avertissements (syntaxe non couverte). N'ajoute `--allow-warnings` que si l'utilisateur accepte une vérification incomplète ; note-le dans `AGENTS.md`.
5. Lance le garde-fou : il doit renvoyer 0. Puis prouve qu'il bloque : ajoute temporairement un import interdit (ex. `domain` qui importe `infrastructure`), relance, constate le code 1, retire l'import et relance (0). Si `python3` manque, dis-le et n'invente pas le résultat.

Ce qu'il vérifie : couche de chaque fichier, motifs de placement, imports statiques TypeScript/JavaScript (`import`/`export ... from`, `import('...')` et `require('...')` littéraux) et Python (`import`, `from ... import`, relatifs compris), alias déclarés, imports locaux introuvables.
Ce qu'il ne vérifie pas (dis-le à l'utilisateur) : les autres langages et fichiers `.vue`/`.svelte` (avertissement, jamais un succès silencieux) ; les imports calculés, `eval`, `exec`, `__import__` (avertissement) ; les `exports` de `package.json` ; le nommage hors des motifs de `placement` ; le comportement à l'exécution. Pour monorepo et serverless, il contrôle les imports entre dossiers, pas la topologie (workspaces, déploiement, fonctions sans état, idempotence, secrets) : ces règles restent dans `AGENTS.md` et la revue.
Ne fais pas de `git commit` sauf demande.

## 5. Skill de projet (garde-fou)
Crée `.claakecode/skills/architecture/SKILL.md` :

```markdown
---
name: architecture
description: Rappelle l'architecture de ce projet (<NOM>) et signale tout fichier placé dans la mauvaise couche. À consulter avant de créer ou déplacer un fichier.
---

# Architecture : <NOM>

<Arborescence en 10 à 20 lignes>

## Règles de dépendance
<Une règle par ligne, ex. « domain n'importe ni application ni infrastructure »>

## Où placer un fichier
<Tableau : type de fichier -> dossier -> motif de nom>

## Garde-fou
Les règles exécutables sont dans `architecture.rules.json`. Vérification : `python3 tools/check_architecture.py . architecture.rules.json` (aussi lancée par la commande de test).
Avant de créer, déplacer ou modifier un import :
1. Trouve la couche du fichier avec le tableau.
2. Si le fichier est dans une autre couche, ou si un import viole une règle, AVERTIS l'utilisateur en une phrase (fichier, couche attendue, règle) et propose le bon chemin. Ne corrige pas en silence.
3. Si le fichier n'a pas de couche claire, demande.
4. Si l'utilisateur confirme qu'il veut déroger, applique, ajoute l'exception (fichier, règle, cible, raison) dans `architecture.rules.json`, puis note-la dans AGENTS.md.
5. Après la modification, lance le garde-fou et corrige jusqu'au code 0.
```
Remplis les `<...>` avec les vraies valeurs de la fiche choisie. N'écris pas de chemin absolu ni de donnée personnelle.

## 6. Fin
Résume en cinq lignes : choix, fichiers créés, commande de test et résultat (garde-fou compris), ce qui n'est pas vérifié, prochaine étape conseillée.

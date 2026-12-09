---
name: nouveau-projet
description: Aide à choisir l'architecture d'un nouveau projet (hexagonale, MVC, par features, monorepo, serverless), puis génère le squelette, un AGENTS.md et un skill de projet qui garde l'architecture. À utiliser avec /nouveau-projet ou quand l'utilisateur démarre un projet.
---

# Nouveau projet : choisir l'architecture

Déclencheur : l'utilisateur écrit `/nouveau-projet`, ou demande de démarrer un projet ou de choisir une architecture.
Ne crée aucun fichier avant l'étape 3 (validation). Les fiches sont dans `architectures/` (à côté de ce fichier) : lis seulement celles dont tu as besoin.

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
3. Une section « Architecture » dans `README.md` : le choix, le schéma, comment lancer les tests.
4. `AGENTS.md` à la racine (crée-le ou complète-le) avec : le choix et la raison en une phrase ; l'arborescence ; les règles de dépendance (qui peut importer qui) ; les conventions de nommage ; la stratégie de test ; la commande de test ; « Si un fichier ne rentre dans aucune couche, demande avant de le placer ».
5. Le skill de projet (étape 5).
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
Avant de créer, déplacer ou modifier un import :
1. Trouve la couche du fichier avec le tableau.
2. Si le fichier est dans une autre couche, ou si un import viole une règle, AVERTIS l'utilisateur en une phrase (fichier, couche attendue, règle) et propose le bon chemin. Ne corrige pas en silence.
3. Si le fichier n'a pas de couche claire, demande.
4. Si l'utilisateur confirme qu'il veut déroger, applique, puis note l'exception dans AGENTS.md.
```
Remplis les `<...>` avec les vraies valeurs de la fiche choisie. N'écris pas de chemin absolu ni de donnée personnelle.

## 6. Fin
Résume en cinq lignes : choix, fichiers créés, commande de test et résultat, ce qui n'est pas vérifié, prochaine étape conseillée.

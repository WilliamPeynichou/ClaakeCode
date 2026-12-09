# MVC (Modèle / Vue / Contrôleur)

## Quand la choisir
- Petite ou moyenne app web classique, CRUD, back-office.
- Le framework impose déjà MVC (Rails, Laravel, Symfony, Django, Express avec conventions).
- Prototype ou équipe seule qui veut aller vite.

## Quand l'éviter
- Beaucoup de règles métier qui finissent dans les contrôleurs ou les modèles (« fat controllers »).
- Plusieurs domaines qui grandissent : passe à par features ou hexagonale.

## Arborescence
```
src/
  models/          # données + règles simples (ORM ou classes)
  views/           # templates, ou sérialiseurs JSON pour une API
  controllers/     # reçoit la requête, appelle un service, renvoie la réponse
  services/        # logique métier qui ne rentre pas dans un modèle
  routes.<ext>     # table des routes
  config/
tests/
```
Suis les dossiers du framework s'il en impose (ne les renomme pas).

## Règles de dépendance
- Controllers -> services -> models. Jamais l'inverse.
- Les vues n'appellent pas la base ; elles reçoivent des données prêtes.
- Pas de logique métier dans les contrôleurs : validation d'entrée, appel de service, réponse.
- Les modèles n'importent ni contrôleur ni vue.

## Tests
- Services et modèles : tests unitaires.
- Contrôleurs : tests de requête (HTTP) sur une base de test.

## Squelette minimal
Une ressource `example` : modèle, service, contrôleur, route, vue ou sérialiseur. Un test de requête qui renvoie 200.

## Garde-fou exécutable
Règles : `rules/mvc.json`. Vérifié : couches `models` / `views` / `services` / `controllers` / `routes` / `config`, sens des imports, motifs `.model` et `.controller`.
Non vérifié : la logique métier dans un contrôleur, une vue qui appelle la base via un paquet externe. Si le framework impose ses dossiers, adapte les globs au lieu de renommer.

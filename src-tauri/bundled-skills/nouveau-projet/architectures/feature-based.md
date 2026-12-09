# Par features (tranches verticales)

## Quand la choisir
- SaaS ou app qui grandit avec plusieurs domaines (facturation, projets, équipes...).
- Équipe de 2 à 5 : chacun travaille dans sa feature sans toucher aux autres.
- Bon compromis entre MVC (simple) et hexagonale (stricte).

## Quand l'éviter
- Très petit projet d'une seule feature : un simple dossier suffit.
- Équipe qui a besoin de couches strictes imposées : préfère hexagonale.

## Arborescence
```
src/
  features/<feature>/
    api/ ou routes      # entrée (HTTP, UI)
    logic/              # règles métier de la feature
    data/               # accès base ou service externe
    types.<ext>
    index.<ext>         # seule porte d'entrée publique de la feature
    <feature>.test.<ext>
  shared/               # code vraiment commun : ui, utils, config, client HTTP
  app/                  # démarrage, routeur, câblage
```

## Règles de dépendance
- Une feature n'importe pas les fichiers internes d'une autre : seulement son `index`.
- `shared` n'importe aucune feature.
- `app` peut importer toutes les features.
- Dans une feature : api -> logic -> data. Pas d'accès base depuis `api`.
- Du code utilisé par 3 features ou plus va dans `shared`. Avant, on le copie.

## Tests
Tests à côté du code de la feature. Un test de bout en bout par feature (entrée -> données). Les tests de `shared` sont unitaires.

## Squelette minimal
Une feature `example` (api, logic, data, index) + `shared/` + `app/`. Un test : la logique renvoie le résultat attendu avec une donnée en mémoire.

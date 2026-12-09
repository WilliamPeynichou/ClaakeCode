# Monorepo front + back

## Quand la choisir
- Front (web, PWA, mobile) et back dans le même dépôt, gérés par les mêmes personnes.
- Types, validations ou contrats d'API à partager entre front et back.
- Un seul flux de CI et de versions.

## Quand l'éviter
- Équipes séparées avec des cycles de release différents.
- Un seul livrable (juste une API ou juste un site).
- Pas d'outil de workspace dans la stack (sinon cela devient pénible).

## Arborescence
```
apps/
  web/              # front (ou mobile)
  api/              # back (peut suivre hexagonale ou par features en interne)
packages/
  contract/         # types et schémas d'API partagés (source de vérité)
  ui/               # composants partagés (optionnel)
package.json        # workspaces (ou pnpm-workspace.yaml, Cargo workspace, ...)
```

## Règles de dépendance
- `apps/*` peuvent importer `packages/*`. `packages/*` n'importent jamais `apps/*`.
- `apps/web` n'importe jamais `apps/api` (ni l'inverse) : tout passe par `packages/contract`.
- Le contrat d'API est modifié dans `packages/contract` en premier, puis le back, puis le front.
- Chaque app a ses propres tests ; `packages/contract` a des tests de schéma.
- Les dépendances externes sont déclarées dans le paquet qui les utilise.

## Tests
- Un test par package/app lancé depuis la racine (`<outil> test` en workspace).
- Un test de contrat : un exemple de réponse valide le schéma.

## Squelette minimal
`apps/api` (une route `/health`), `apps/web` (une page qui appelle `/health`), `packages/contract` (type de la réponse). Un test qui valide le schéma de `/health`.

## Garde-fou exécutable
Règles : `rules/monorepo.json`. C'est un contrôle de frontières entre dossiers : `apps/web` et `apps/api` ne s'importent pas, `packages/*` n'importent pas `apps/*`. Remplace `@example/` par le nom réel du workspace et déclare chaque paquet dans `aliases`, sinon son import est vu comme externe.
Non vérifié (topologie) : la configuration des workspaces, les versions, les `exports` de `package.json`, l'ordre contrat -> back -> front, la CI par paquet. L'intérieur d'une app peut avoir ses propres couches : ajoute-les dans les mêmes règles.

# Hexagonale / Clean (3 couches)

## Quand la choisir
- API ou back avec des règles métier qui comptent et un produit qui va durer.
- Besoin de changer de base, de fournisseur d'auth ou de paiement sans toucher au métier.
- Tests unitaires rapides du métier, sans base ni réseau.

## Quand l'éviter
- Prototype, CRUD simple, script : trop de fichiers pour peu de valeur.
- Équipe seule sur un petit outil : MVC suffit.

## Arborescence (alignée sur le skill « back » : domain / application / infrastructure)
```
src/
  common/                  # transversal : guards, filtres, pipes, types partagés
  modules/<module>/
    domain/
      entities/<name>.entity.ts
      ports/<name>.repository.port.ts   # interface + token Symbol
    application/
      usecases/<action>-<name>.usecase.ts
      dtos/<action>-<name>.dto.ts, <name>-response.dto.ts
      transformers/<name>.transformer.ts
    infrastructure/
      repositories/<db>-<name>.repository.ts
      mappers/<name>.mapper.ts
      controllers/<name>.controller.ts
    <name>.module.ts       # câblage (injection)
```
Un dossier par module métier (users, auth, billing...). Adapte les extensions à la stack (`.py`, `.php`, `.go`...).

## Règles de dépendance
- Les dépendances pointent vers l'intérieur : infrastructure -> application -> domain.
- `domain` n'importe rien d'extérieur (ni framework, ni ORM, ni autre couche).
- `application` importe `domain` seulement. Pas d'ORM ni de décorateurs de framework.
- `infrastructure` implémente les ports et expose HTTP. Le câblage est dans `<name>.module.ts`.
- Un module n'importe pas l'infrastructure d'un autre module ; il passe par un port ou un use case.
- Chaque port a un token d'injection `UPPER_SNAKE_CASE` défini dans le fichier du port.

## Nommage
`<name>.entity`, `<name>.repository.port`, `<action>-<name>.usecase`, `<action>-<name>.dto`, `<name>-response.dto`, `<name>.transformer`, `<db>-<name>.repository`, `<name>.mapper`, `<name>.controller`, `<name>.module`.

## Tests
- Domain et use cases : tests unitaires avec un faux repository en mémoire (rapides, sans I/O).
- Infrastructure : quelques tests d'intégration (repository sur base de test, un test HTTP par contrôleur).

## Squelette minimal
Un module `example` avec : entité, port + token, use case `create-example`, repository en mémoire, contrôleur, module de câblage, `common/` vide. Un test : le use case crée une entité via le repository en mémoire.

## Garde-fou exécutable
Règles : `rules/hexagonal.json`. Vérifié : couches `domain` / `application` / `infrastructure` / câblage / `common`, sens des imports, motifs `.entity`, `.usecase`, `.controller`, aucun paquet externe dans `domain` et `application`.
Non vérifié : un module qui importe l'infrastructure d'un autre module (les couches regroupent tous les modules), le token `UPPER_SNAKE_CASE` des ports. En Python, autorise dans `allowedExternal` les modules standard voulus.

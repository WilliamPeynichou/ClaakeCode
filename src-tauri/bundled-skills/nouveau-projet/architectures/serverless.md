# Serverless (fonctions + services managés)

## Quand la choisir
- Trafic faible ou très variable ; on paie à l'usage.
- Hébergement Cloudflare Workers, Vercel, AWS Lambda, Netlify.
- Back léger, événementiel (webhooks, cron, files de messages).

## Quand l'éviter
- Traitements longs ou connexions persistantes lourdes sans offre adaptée.
- Beaucoup d'état en mémoire ou besoin de latence très stable (démarrages à froid).
- Besoin fort d'éviter le verrouillage chez un fournisseur.

## Arborescence
```
src/
  handlers/        # un fichier par entrée : http, cron, queue (fin, sans logique)
  core/            # logique métier pure (aucune API de la plateforme)
  adapters/        # stockage, files, auth, appels externes (la plateforme est ici)
  config/          # bindings, variables, validation de l'environnement
infra/             # wrangler.toml, vercel.json, serverless.yml...
test/
```

## Règles de dépendance
- handlers -> core -> (ports) ; adapters implémentent les ports de `core`.
- `core` n'importe pas la plateforme (pas de `env`, pas de SDK cloud).
- Un handler lit la requête, valide, appelle `core`, formate la réponse.
- Les handlers sont sans état : tout état va dans un service managé (base, KV, objet).
- Pas de secret dans le code ni dans `infra/` : variables d'environnement ou secrets de la plateforme.
- Les fonctions sont idempotentes quand elles reçoivent des événements (retries possibles).

## Tests
- `core` : tests unitaires purs.
- Handlers : test local avec l'émulateur de la plateforme (ex. `wrangler dev`, `vercel dev`) ou une requête simulée. Jamais contre la production.

## Squelette minimal
Un handler HTTP `/health`, un `core/example`, un adapter en mémoire, la config d'infra locale. Un test du `core` + un test du handler.

## Garde-fou exécutable
Règles : `rules/serverless.json`. Vérifié : couches `handlers` / `core` / `adapters` / `config` dans `src/`, `core` sans paquet externe (donc sans SDK de plateforme), motifs `.handler` et `.adapter`.
Non vérifié (topologie et exécution) : la configuration `infra/`, les handlers sans état, l'idempotence, l'absence de secret, les démarrages à froid. Ces règles restent dans `AGENTS.md` et la revue. Un fichier d'entrée imposé par la plateforme (ex. `src/index.ts`) doit être ajouté à une couche.

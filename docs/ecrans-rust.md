# Les écrans en Rust

Depuis la 0.9.0, les nouveautés de Claake se font en Rust, écran compris (décision de William, 28 décembre 2026). Le premier est l'orchestrateur : `crates/claakecode-app/src/relay/screen.rs`. Les écrans plus anciens restent en TypeScript ; un petit ajout dans l'un d'eux se fait dans sa langue.

## Comment ça marche

Rust garde l'état, décide, et dessine la page en HTML. La fenêtre met le dessin en place et dit ce que fait la personne. Un seul composant, `src/components/RustScreen.tsx`, sert à tous les écrans : il ne connaît aucun d'eux.

Le dessin donne à chaque élément la valeur Rust qui reviendra quand on s'en sert :

| Attribut | Ce qui revient |
|---|---|
| `data-act` | cette action, quand on presse un bouton, change un champ ou ferme une fenêtre avec Échap |
| `data-live` | avec `data-act`, à chaque lettre |
| `data-keys` | une action par touche : `Enter`, `Shift+ArrowUp`, `Mod+z` |
| `data-stage` | la partie où l'on déplace des choses : souris, molette, pincement, taille |
| `data-grab` | dans cette partie, ce que la main attrape |
| `data-go` | un autre endroit de l'app, que la fenêtre ouvre |

L'action est une valeur d'un `enum` : le dessin et la réponse ne peuvent pas se désaccorder. Un champ où l'on écrit garde ses mots pendant qu'on redessine, un élément présent dans les deux dessins reste le même (`src/lib/drawing.ts`) : le curseur, le défilement et les animations continuent. Il est reconnu à sa balise, son `id` et sa classe : ce qui change se dit dans les autres attributs.

**Assez vite pour la main.** Chaque geste fait un aller-retour : du geste à la page changée, 7 ms sous Linux comme sous Windows (médiane de 100 gestes, le 28 décembre 2026, sur les machines de GitHub, avec une app de test ; 8 à 12 ms pour les plus lents). Dans une app publiée, la part de Rust est cinq fois plus courte : 1 ms au lieu de 5. Une image d'écran dure 16 ms. `tests/app/relay.mjs` et `local.mjs` écrivent cette mesure. Pas mesuré sur un Mac.

**Plus léger.** Le code web de l'app a perdu 30 Ko avec le premier écran.

## En faire un

1. Un état et ses actions, dans le module de la nouveauté : `on(event)` change l'état, `draw()` rend un dessin numéroté. `crates/claakecode-app/src/screen.rs` a les événements, les icônes, les durées et les nombres.
2. Le HTML avec `maud`, qui protège tous les textes : un nom de boîte ou une réponse de modèle ne devient jamais du code. Ne pas utiliser `PreEscaped` pour un texte.
3. Les textes dans les deux langues, côte à côte : `say("Annuler", "Undo")`.
4. Deux commandes dans `src-tauri` : ouvrir, et recevoir un événement. Un travail long s'arrête quand l'écran s'en va.
5. `<RustScreen open send tells onGo />` dans la page.

## Tester

- En Rust, sans fenêtre : `relay/screen_tests.rs` presse les boutons du dessin et lit le suivant.
- Dans une page : `tests/e2e/rustScreen.ts` y met le vrai écran, servi par `crates/claakecode-app/examples/relay_screen.rs`, avec des modèles joués. Avant : `cargo build -p claakecode-app --example relay_screen`.
- Dans la vraie app : `tests/app/relay.mjs`, et `tests/app/local.mjs` sous Windows.

## Pourquoi pas autrement ?

- **WebAssembly** (Rust qui tourne dans la page) : il aurait fallu ouvrir la règle de sécurité de la fenêtre (`script-src`), ajouter une étape et un outil à la construction, et des commandes pour chaque échange avec l'app. Ici, l'écran parle directement au reste.
- **Une fenêtre sans page web** : une autre police, d'autres boutons, une seconde boucle d'événements à côté de Tauri.

# Prompt d'implémentation de la factory

À coller dans un chat Claake Code ouvert sur ce dépôt, branche `plan/factory-python`.

---

Implémente la factory Python décrite dans `docs/factory/SPEC.md`. Lis la spec en entier avant d'écrire quoi que ce soit, puis lis le code qu'elle cite : `crates/claakecode-app/src/prime.rs` (`Sidecar::start`, `sidecar_env`), `src-tauri/src/rlm.rs`, `src-tauri/tauri.conf.json`, et pour le format des skills Python de Prime, `skills/goal/` et `prime-agent-runtime/src/rlm/__init__.py` du fork `WilliamPeynichou/prime-agent` au SHA épinglé dans `scripts/prepare-prime-sidecar.mjs`.

Règles :

1. **Avance lot par lot** (SPEC §10), dans l'ordre. Un lot = un commit (`feat(factory): Lx …`). Ne commence pas un lot tant que le précédent n'est pas vert.
2. **Arrête-toi après L0** et montre-moi `docs/factory/L0.md` : la réponse à chaque question de la §11, avec la preuve (commande lancée, sortie observée) et ta recommandation. J'arbitre avant L1.
3. **Tests d'abord** à chaque lot : écris les tests, montre qu'ils échouent pour la bonne raison, puis écris le code.
4. **Bibliothèque standard Python uniquement**, Python ≥ 3.11, tests en `unittest`. Le chemin `verify` et la CLI n'importent jamais `rlm`.
5. **Aucun markdown d'instruction pour les modèles.** Les consignes des enfants vivent dans `src/factory/prompts.py`. Le `SKILL.md` ne contient que le frontmatter et les signatures de l'API de la §8.
6. **Aucune fonction ne permet à un modèle de déclarer un run fini.** Seul `verify()` décide.
7. Ne touche pas à `crates/claakecode-app/src/run_engine.rs`. Ne pousse rien, ne tague rien, ne publie rien.
8. Si la spec est ambiguë ou contredite par le code réel, arrête-toi et pose la question au lieu de deviner. Si tu dois t'écarter de la spec, mets la spec à jour dans le même commit et dis-le.
9. Mets à jour la carte de fichiers d'`AGENTS.md` pour chaque fichier créé (L4 au plus tard).

À la fin de chaque lot, donne-moi : le commit, les tests ajoutés et leur résultat, et ce qui reste ouvert.

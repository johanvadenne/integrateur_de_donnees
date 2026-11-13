# ADR courts — écarts audit v0

## ADR-A1 — Orchestration DAG en API

- **Décision** : les runs studio passent par `api/src/runner.rs` ; l’engine
  fournit `EvalUserCode` (+ `ExecutePipeline` trivial surtout tests).
- **Pourquoi** : connecteurs fichier/FTP déjà dans l’API ; WASM sandbox isolé.
- **Conséquence** : cancel mid-eval doit être câblé API→engine (`eval_id`) ;
  FT-05 « pipeline dans l’engine » ≠ path prod actuel.

## ADR-A2 — FT-06 nœud Connexion reporté

- **Décision** : v0 garde `source` / `target` séparés + connecteurs file family.
- **Pourquoi** : FT-11 I/O livré ; unifier le nœud Connexion = slice produit.
- **Conséquence** : FT-06 critères restent ouverts sans bloquer v0 studio.

## ADR-A3 — Drafts onglets mémoire seule

- **Décision** : FT-23 stash mémoire ; meta sessionStorage sans dirty/graphe.
- **Pourquoi** : éviter secrets/graphes en storage persistant.
- **Conséquence** : F5 perd brouillons — dette UX documentée (P0 UX audit).

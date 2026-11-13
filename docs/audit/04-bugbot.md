# Audit — Bugbot (qualité / bugs)

- Date : 2026-11-12
- Scope : hors `archive/`

## Critique

1. **Cancel inefficace pendant filtre/script WASM** — `runner` ne check cancel
   qu’entre nœuds ; `eval_id` vide → pas de `cancel_eval` mid-WASM.
2. **Polling live multi-onglets** — `pollLiveExecution` n’est pas stoppé au
   switch d’onglet → logs/status écrasés.
3. **Course `editor.load()`** — bascule rapide d’onglets sans mutex load.

## Élevé

4. Drafts perdus au F5 (`openFlows` mémoire seule ; dirty reset).
5. Nav Studio/Ops sans confirm dirty (stash seulement) — risque UX écrasement.
6. Cancel HTTP marque `cancelled` avant finalize worker → `log_tree` perdu.
7. Ops exécution détail : pas de reload sur changement `params.id`.

## Moyen / faible

- Pas de cancel dans UI Live logs
- `signal_cancel` silencieux si mutex map échoue
- Pas de cancel mid read/write I/O
- Double chemin engine ExecutePipeline vs API runner

## Priorités fix

1. Propager cancel + `eval_with_id` dans boucles row ; check avant write_target
2. clearRunPoll + gardes id sur poll live / loadFlow
3. Mutex/abort sur Rete `load()`
4. Persister dirty (et idéalement draft) session
5. `$effect` sur ops `[id]`
6. Align cancel_execution + log_tree

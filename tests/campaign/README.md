# Campagne FT-15 / FT-16 (P3)

Prérequis : API `:8080`, engine gRPC (filtre/script), front `:5173` (smoke UI),
`jq`, Python 3.

```bash
./tests/campaign/gen_volume.sh   # 10k + ~25 Mo
./tests/campaign/run_ft15.sh
# SKIP_UI=1 ./tests/campaign/run_ft15.sh
./tests/campaign/ft20_incoming.sh   # include / exclude / préfixe (skip si API down)
```

Comptes : `demo@borderflow.local` (admin) · `viewer@borderflow.local` (lecture)  
Flux : dossier **Campagne FT-15** (+ **Campagne FT-20** pour `ft20_incoming.sh`)  
Rapport : `last-report.txt` · `last-report-ft20.txt` · sorties : `out/` · fixtures : `fixtures/`

## Blocs

| ID | Contenu |
|----|---------|
| S1–S2 | Happy filter/transform + join (CSV) |
| MOD-* | sort / aggregate / dedupe / switch / if_else |
| E_* | taxonomie erreurs |
| **P3** | filter + script **JS / Python / Rust** (ok + fail) ; csv→jsonl |
| S6 | cancel sur gros volume |
| S7–S10 | N runs, parallèle, Viewer, volume 10k |
| Smoke UI | optionnel |
| **FT-20** | `ft20_incoming.sh` — include / exclude / include vide / préfixe on|off |

Lire `last-report.txt` : chaque ligne `PASS` / `FAIL` / `SKIP`, fin
`CAMPAGNE OK` ou `CAMPAGNE KO`.

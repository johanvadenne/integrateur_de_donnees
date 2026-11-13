#!/usr/bin/env bash
# Génère fixtures volume FT-15 (non commitées).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
FIX="$ROOT/tests/campaign/fixtures"
mkdir -p "$FIX"
ROWS_10K="${ROWS_10K:-10000}"
ROWS_BIG="${ROWS_BIG:-120000}"
PAD_LEN="${PAD_LEN:-200}"

[[ -f "$FIX/clients_small.csv" ]] || cp "$ROOT/local_connexion_test/clients.csv" "$FIX/clients_small.csv"

python3 - "$FIX" "$ROWS_10K" "$ROWS_BIG" "$PAD_LEN" <<'PY'
import sys
from pathlib import Path
fix, n10, nbig, pad_len = Path(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
pad = "x" * pad_len

def gen(path: Path, n: int) -> None:
    with path.open("w", encoding="utf-8") as f:
        f.write("id,nom,email,ville,pays,actif,score,note\n")
        for i in range(1, n + 1):
            actif = 0 if i % 3 == 0 else 1
            pays = "FR" if i % 2 == 0 else "BE"
            f.write(
                f"{i},User{i},u{i}@ex.com,Ville{i%50},{pays},{actif},{i%100},{pad}-{i}\n"
            )

gen(fix / "volume_10k.csv", n10)
gen(fix / "volume_big.csv", nbig)
for name in ("volume_10k.csv", "volume_big.csv"):
    p = fix / name
    print(name, "lines", sum(1 for _ in p.open()) - 1, "bytes", p.stat().st_size)
PY

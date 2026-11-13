# FT-22 — Formats I/O selon connecteur

- Statut: ready — **v0 livré**
- Owner: Frontend + Backend (connectors)
- Liens : [FT-18](18-studio-module-ux-pass.md), [FT-06](06-nodes-connectors.md),
  [FT-03](03-connections-secrets.md)

## État livré (v0)

| Attendu fiche | Réalité |
|---------------|---------|
| Manifest formats / connecteur | `frontend/src/lib/editor/formats.ts` |
| UI dynamique | `IoPanel` : formats après choix connecteur ; masqués sinon |
| csv / json / jsonl / raw | Parse + encode runner ; preview connectors |
| Séparateurs | UI pour `csv` et `raw` seulement |
| Reset format | Changement connecteur incompatible → premier format + clear schéma |

**Reste** : code erreur `E_IO` (campagne couvre déjà `E_IO` scénario)
unifié (aujourd’hui `BadRequest`) ; Excel/Parquet/XML hors slice.

## Objectif

Afficher et honorer les **formats de fichier** selon le **type de connecteur**
sélectionné — sans placeholder trompeur ni liste figée CSV-only.

## Périmètre / Non-objectifs

**In**

- Catalogue formats par `connector_type` (`file` / `ftp` / `sftp`)
- UI Source/Cible : options dynamiques
- Options séparateurs seulement si le format les requiert
- Lecture / écriture runner + test / Lire schéma pour les 4 formats v0

**Out**

- Excel / Parquet / XML
- Nœud Connexion unique (reste FT-06)

## Concepts & modèle de données

### Manifest formats

```ts
type FormatId = 'csv' | 'json' | 'jsonl' | 'raw';

const FORMATS_BY_CONNECTOR: Record<string, FormatId[]> = {
  file: ['csv', 'json', 'jsonl', 'raw'],
  ftp: ['csv', 'json', 'jsonl', 'raw'],
  sftp: ['csv', 'json', 'jsonl', 'raw']
};
```

| Format | Options UI | Notes runner |
|--------|------------|--------------|
| `csv` | séparateurs | header + rows |
| `json` | — | array d’objets ou objet unique |
| `jsonl` | — | une ligne JSON / row |
| `raw` | séparateurs | split texte |

### Config I/O

```json
{
  "connection_id": "…",
  "path": "…",
  "format": "csv|json|jsonl|raw",
  "separators": ["semicolon", "newline"],
  "fields": [{ "name": "…", "type": "string" }]
}
```

## Contrats (API REST / gRPC / events UI)

- `parse_tabular` / `encode_tabular` (runner) + `preview_bytes` (connectors)
- Erreur parse JSON invalide → `BadRequest` (alias produit `E_IO` à unifier plus tard)
- Test nœud / Lire schéma : preview selon format

## Critères d’acceptation

- [x] Sans connecteur : pas de chemin ; formats non proposés
- [x] Avec connecteur file/ftp/sftp : liste csv, json, jsonl, raw
- [x] Round-trip campagne : lire csv → écrire jsonl (ou json) réussi (`P3 csv→jsonl`, 2026-11-13)
- [x] Format `raw` : UI séparateurs
- [x] Changement de connecteur incompatible reset le format
- [x] Test unitaire API : cas json / jsonl (`json_roundtrip_headers`)
- [x] JSON invalide / illisible → erreur explicite (pas de succès)

## Décisions figées

- v0 = 4 formats pour file/ftp/sftp
- Excel / Parquet / XML = hors slice
- Manifest front (`formats.ts`) ; miroir comportement API dans runner/connectors

## Références

- `formats.ts`, `IoPanel.svelte`
- `api/src/runner.rs` (`parse_tabular` / `encode_tabular`)
- `api/src/connectors/mod.rs` (`preview_bytes`)

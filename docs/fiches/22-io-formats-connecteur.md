# FT-22 — Formats I/O selon connecteur

- Statut: ready — **v2 livré** (vague métier fichier)
- Owner: Frontend + Backend (connectors)
- Liens : [FT-18](18-studio-module-ux-pass.md), [FT-06](06-nodes-connectors.md),
  [FT-03](03-connections-secrets.md),
  [catalogue](../catalogue-connecteurs-formats.md)

## État livré

| Attendu fiche | Réalité |
|---------------|---------|
| Manifest formats / connecteur | `frontend/src/lib/editor/formats.ts` |
| UI dynamique | `IoPanel` : formats après choix connecteur ; masqués sinon |
| csv / json / jsonl / raw | Parse + encode runner ; preview connectors |
| **xlsx / xml / parquet** | Parse + encode + preview (v1) |
| **tsv / yaml / toml / ini / md / fixed** | Parse + encode (v2) |
| **xls / ods / html** | Lecture seule (v2) |
| Séparateurs | UI pour `csv` et `raw` seulement |
| Options | `sheet`/`sheets`, `xml_row_tag`, `fixed_widths`, `html_table_index` |
| Multi-feuilles | xlsx / xls / ods : picker ; ≥2 → ports `sheet_i` |
| Reset format | Changement connecteur incompatible → premier format + clear schéma |

**Reste hors slice** : `E_IO` unifié ; écriture `xls`/`ods`/`html` ; compression ;
nouveaux connecteurs (S3, SQL…) ; Avro/ORC/PDF.

## Objectif

Afficher et honorer les **formats de fichier** selon le **type de connecteur**
sélectionné — sans placeholder trompeur ni liste figée CSV-only.

## Périmètre / Non-objectifs

**In**

- Catalogue formats par `connector_type` (`file` / `ftp` / `sftp`)
- UI Source/Cible : options dynamiques ; formats lecture seule masqués en écriture
- Lecture / écriture runner + test / Lire schéma
- Vague A métier : tsv, yaml, toml, ini, md, fixed, html (S), xls/ods (S)

**Out**

- Compression (`gzip`/`zip`…)
- Avro / ORC / feather / PDF / EDI
- Nouveaux connecteurs transport (S3, GCS…)
- Nœud Connexion unique (reste FT-06)

## Concepts & modèle de données

### Manifest formats

Voir `formats.ts` — famille fichier complète v2.

| Format | Options UI | Notes runner |
|--------|------------|--------------|
| `csv` | séparateurs | header + rows |
| `tsv` | — | tab forcé |
| `json` / `jsonl` | — | objets |
| `raw` | séparateurs | split texte |
| `xlsx` | `sheet` / `sheets` | S/C ; multi → `sheet_i` |
| `xls` / `ods` | `sheet` / `sheets` | lecture seule (calamine) |
| `xml` | `xml_row_tag` | |
| `yaml` / `toml` | — | toml écrit via `[[items]]` |
| `ini` | — | sections → lignes |
| `md` | — | 1ʳᵉ table GFM |
| `fixed` | `fixed_widths` | ex. `10,20,15` |
| `html` | `html_table_index` | lecture seule |
| `parquet` | — | colonnes → strings |

### Config I/O

```json
{
  "connection_id": "…",
  "path": "…",
  "format": "csv|tsv|…",
  "separators": ["semicolon", "newline"],
  "sheet": "Feuille1",
  "sheets": ["clients", "commandes"],
  "xml_row_tag": "row",
  "fixed_widths": [10, 20, 15],
  "html_table_index": 0,
  "fields": [{ "name": "…", "type": "string" }]
}
```

## Contrats (API REST / gRPC / events UI)

- `parse_tabular` / `encode_tabular` / `preview_tabular` / `list_xlsx_sheets`
- `POST .../connections/{id}/sheets` `{ path }` → `{ sheets: string[] }`
- Erreur parse invalide → `BadRequest`

## Critères d’acceptation

- [x] file/ftp/sftp : formats v0 + v1 + vague A
- [x] Round-trip unitaire tsv / yaml / toml / ini / md / fixed
- [x] html lecture table ; xls/ods/html écriture refusée clairement
- [x] UI : largeurs / index table / feuilles selon format
- [x] Multi-feuilles xlsx/xls/ods
- [x] Tests `cargo test -p borderflow-api tabular::`

## Décisions figées

- v0 texte → v1 xlsx/xml/parquet → **v2 vague métier A**
- Modèle tabulaire inchangé : ligne 0 = headers
- Compression et analytique (avro…) = slices suivantes

## Références

- `formats.ts`, `IoPanel.svelte`, `SheetPickerDialog.svelte`
- `api/src/tabular.rs`
- `docs/recherche-formats-io.md` vague A

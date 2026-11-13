# Recherche formats I/O — BorderFlow

- Date : 2026-11-12
- Statut : recherche produit (pas encore FT d’implémentation)
- Sources : Azure Data Factory, Airbyte File, Dataiku DSS, Talend Data Prep,
  Pentaho/PDI, Spark SQL, archive BorderFlow (`spec` § parsers), FT-22 actuel

## Déjà livré (FT-22)

| Id | Source | Cible | Notes |
|----|--------|-------|-------|
| `csv` | oui | oui | séparateurs |
| `json` | oui | oui | array / objet |
| `jsonl` | oui | oui | 1 JSON / ligne |
| `raw` | oui | oui | texte + séparateurs |

## Cadre d’analyse

Deux familles distinctes :

1. **Formats tabulaires / sérialisation** — round-trip Source ↔ Cible (lignes → fichier → lignes).
2. **Sorties document / rapport** — **cible seule** (ex. PDF) : pas un parseur symétrique ; template + rendu.

Compressions (`gzip`, `zip`, `bzip2`, `snappy`, `zstd`) = **couche transport**, pas des formats métier (à traiter à part, comme ADF).

## Catalogue utile — priorisé BorderFlow

### Vague A — métier fichier (fort ROI)

| Id | Source | Cible | Pourquoi | Crates / pistes Rust |
|----|--------|-------|----------|----------------------|
| `tsv` | oui | oui | CSV tab très fréquent ; trivial | même stack `csv` |
| `xlsx` | oui | oui | Standard bureau (Talend, ADF, Airbyte, Dataiku) | `calamine` + `rust_xlsxwriter` (déjà prévu archive) |
| `xls` | oui | optionnel | Legacy ; souvent absorbé par calamine lecture | calamine |
| `xml` | oui | oui | EDI / SOAP / exports ERP ; XPath pour « row » | `quick-xml` (archive) |
| `yaml` | oui | oui | Config / API ; Airbyte File le liste | `serde_yaml` |
| `toml` | oui | oui | Config technique | `toml` crate |

### Vague B — analytique / data lake

| Id | Source | Cible | Pourquoi | Pistes |
|----|--------|-------|----------|--------|
| `parquet` | oui | oui | Standard lakehouse (ADF, Spark, Airbyte, Dataiku) | `parquet` / arrow-rs |
| `avro` | oui | oui | Schema registry, Kafka, ADF | `apache-avro` |
| `orc` | oui | oui | Hive / Hadoop ; ADF | orc crates (plus lourd) |
| `feather` / `arrow` | oui | oui | Airbyte Feather ; échange Arrow | arrow-rs IPC |
| `delta` / `iceberg` / `hudi` | lecture limitée | écriture limitée | **Tables** + métastore, pas un simple fichier path | hors connecteur file simple → connecteur lake dédié |

### Vague C — texte structuré / niches fréquentes

| Id | Source | Cible | Pourquoi |
|----|--------|-------|----------|
| `fixed` | oui | oui | Mainframe / bank positional (Dataiku, Airbyte FWF) |
| `html` | oui | faible | Tables HTML scrapées (archive `scraper`) ; cible rare |
| `md` | oui | oui | Tables Markdown ; utile docs / exports légers |
| `ini` / `properties` | oui | oui | Config Java/legacy |
| `geojson` | oui | oui | Variante JSON spatiale (Oracle Data Load le cite) |
| `msgpack` | oui | oui | Binaire compact JSON-like |
| `protobuf` | oui | oui | Streams / Kafka (Spark) — besoin schéma `.desc` |
| `ebcdic` / `cobol copybook` | oui | rare | Mainframe (Pentaho) — niche |

### Vague D — documents / rapports (**cible asymétrique**)

| Id | Source | Cible | Recommandation BorderFlow |
|----|--------|-------|---------------------------|
| `pdf` | **non** (OCR hors scope) | **oui** | **Générateur PDF** = nœud/cible dédié, pas un `format` tabulaire |
| `docx` | non | optionnel | Même famille « rapport » |
| `html_report` | non | optionnel | Export mise en page |
| `rtf` / `odt` | non | faible | Jasper/BIRT les citent ; ROI faible |

**PDF — modèle recommandé**

- Pas `format: "pdf"` sur un write CSV-like.
- Plutôt : **cible `pdf`** ou nœud `report/pdf` avec :
  - template (HTML→PDF, ou layout simple colonnes/titre/pied)
  - mapping champs → zones
  - options page (A4, paysage, en-tête)
- Libs Rust possibles : `printpdf`, `genpdf`, HTML→PDF (`headless_chrome` lourd), ou service externe.
- Lecture PDF → tableau = OCR / extraction non fiable → **hors v0**.

### Vague E — hors scope (sauf besoin explicite)

| Domaine | Exemples | Raison |
|---------|----------|--------|
| Media | PNG, JPG, MP3, MP4 | Pas tabulaire ; binary copy éventuellement |
| Office riche | PPTX, DOC (binaire ancien) | Complexité / pas ETL |
| Pickle / RDS | sérialisation langage | Dangereux + non portable |
| Excel macro `.xlsm` | macros | Sécurité |
| Database dumps | SQL dump, mysqldump | Connecteur SQL préférable |
| Spreadsheet Google | native API | Connecteur, pas format fichier |

## Comparatif marché (synthèse)

| Outil | Formats fichiers notables |
|-------|---------------------------|
| **ADF** | Delimited, Excel, JSON, XML, Avro, ORC, Parquet, Binary + codecs |
| **Airbyte File** | CSV, JSON/JSONL, Excel (+ binary wb), FWF, Feather, Parquet, YAML ; pas HTML/XML/Pickle |
| **Dataiku** | CSV/TSV, Excel, Fixed, Parquet, Avro, ORC, XML, JSON |
| **Talend Prep** | Separated, XLS/XLSX ; HDFS/S3 + Avro/Parquet |
| **Pentaho** | XML, JSON, Excel, CSV, Avro, Parquet, ORC, EBCDIC |
| **Archive BF** | JSON, CSV, XML, HTML, YAML, TOML, Excel, Parquet, Avro |

## Proposition de roadmap BorderFlow

| Slice | Formats | Nature |
|-------|---------|--------|
| **FT-I/O-1** | `tsv`, `xlsx` (+ `xls` lecture), `xml`, `yaml` | Tabulaire file/ftp/sftp |
| **FT-I/O-2** | `parquet`, `avro` | Analytique |
| **FT-I/O-3** | `pdf` **cible seule** (générateur) | Rapport / document |
| **FT-I/O-4** | `fixed`, `toml`, `feather`, `orc` | Selon demande |
| Plus tard | protobuf, geojson, delta/iceberg (connecteurs) | |

## Décisions à figer avant code

1. PDF = **cible générateur** (template) vs format I/O symétrique → **recommandé : générateur**.
2. Excel multi-feuilles : feuille nommée / index / toutes (concat).
3. XML : XPath « row » obligatoire + attributs vs éléments.
4. Parquet/Avro : types BorderFlow (`string|integer|…`) ↔ types natifs.
5. Compression gzip/zip : transparente sur csv/json/parquet ?

## Références

- https://learn.microsoft.com/en-us/azure/data-factory/supported-file-formats-and-compression-codecs
- https://docs.airbyte.com/integrations/sources/file
- https://doc.dataiku.com/dss/latest/connecting/formats/index.html
- https://help.qlik.com/talend/en-US/data-preparation-user-guide/8.0/file-formats-supported-by-talend-data-preparation
- `archive/spec-integrateur-v2.md` § parsers
- `docs/fiches/22-io-formats-connecteur.md`

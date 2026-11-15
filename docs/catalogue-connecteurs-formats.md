# Catalogue — connecteurs, formats, protocoles (BorderFlow)

- Date : 2026-11-12
- Objet : **liste la plus complète possible** de ce qu’on *peut* implémenter
  (pas un engagement de roadmap). Sources : ADF, Airbyte (~600–700), n8n
  (~2000 apps), archive BF, FT-03/06/22.
- Aujourd’hui livré : connecteurs `file` | `ftp` | `sftp` + formats
  `csv|json|jsonl|raw`.

Légende direction : **S** = source (lire) · **C** = cible (écrire) · **S/C** = les deux.

---

## 1. Taxonomie (familles)

| # | Famille | Rôle |
|---|---------|------|
| A | Fichiers & stockage objet | Chemins / buckets + **format** de payload |
| B | Bases relationnelles (SQL) | Tables / requêtes |
| C | NoSQL & caches | Documents, clés, graphes |
| D | Warehouses & lakes | Analytique cloud / table formats |
| E | Protocoles génériques | HTTP, OData, ODBC, JDBC… |
| F | Messaging & event streams | Files, topics, CDC streams |
| G | Email & collaboration docs | IMAP/SMTP, Sheets, Drive… |
| H | SaaS métier (apps) | CRM, ERP, support, ads… |
| I | Déclencheurs (triggers) | Ce qui *lance* un flux (≠ connecteur data) |
| J | Sorties document / rapport | PDF, etc. (souvent **C seule**) |
| K | Transverse | Auth, compression, chiffrement transport |

---

## 2. A — Fichiers & stockage objet (connecteurs)

Le **connecteur** transporte des octets ; le **format** décrit comment parser/encoder
les lignes (voir §3).

| Connecteur | S/C | Notes |
|------------|-----|-------|
| **file** (FS local / sandbox) | S/C | **Livré** |
| **ftp** | S/C | **Livré** (write selon impl.) |
| **ftps** | S/C | FTP + TLS |
| **sftp** | S/C | **Livré** |
| **scp** / SSH FS | S/C | Variante SFTP |
| **smb** / CIFS / Windows share | S/C | Réseau Windows |
| **nfs** | S/C | Rare en produit cloud |
| **webdav** | S/C | |
| **hdfs** | S/C | Hadoop |
| **amazon_s3** | S/C | + S3-compatible (MinIO, R2, etc.) |
| **gcs** (Google Cloud Storage) | S/C | |
| **azure_blob** | S/C | |
| **azure_files** | S/C | |
| **azure_datalake_gen1** | S/C | Legacy |
| **azure_datalake_gen2** | S/C | |
| **oracle_object_storage** | S/C | |
| **ibm_cos** | S/C | |
| **backblaze_b2** | S/C | |
| **wasabi** | S/C | S3-compatible |
| **dropbox** | S/C | |
| **box** | S/C | |
| **google_drive** | S/C | |
| **onedrive** / SharePoint files | S/C | |
| **sharepoint** (listes + fichiers) | S/C | |
| **egnyte** | S/C | |
| **nextcloud** / ownCloud | S/C | WebDAV-like |

---

## 3. Formats de fichier (payload sur connecteurs fichier)

### 3.1 Déjà livrés

`csv` · `tsv` · `json` · `jsonl` · `raw` · `xlsx` · `xls` · `ods` · `xml` · `yaml` · `toml` · `ini` · `md` · `fixed` · `html` · `parquet` (file/ftp/sftp, FT-22 v2)

### 3.2 Texte / semi-structuré

| Format | S/C | Notes |
|--------|-----|-------|
| `tsv` | S/C | Livré (FT-22 v2) |
| `psv` / `dsv` | S/C | Pipe / délimiteur custom (souvent = csv + sep) |
| `fixed` / `fwf` | S/C | Livré (`fixed`, `fixed_widths`) |
| `xml` | S/C | Livré (FT-22) : `xml_row_tag` ; XPath plus tard |
| `html` | S | Livré lecture tables (`html_table_index`) |
| `yaml` | S/C | Livré (FT-22 v2) |
| `toml` | S/C | Livré (FT-22 v2) — écriture `items = [{…}]` |
| `ini` / `properties` | S/C | Livré `ini` (FT-22 v2) |
| `md` (tables) | S/C | Livré 1ʳᵉ table GFM |
| `rss` / `atom` | S | Feeds |
| `edi` / `edifact` / `x12` | S/C | B2B (lourd) |
| `hl7` / `fhir_json` | S/C | Santé |
| `geojson` / `topojson` / `kml` / `gpx` | S/C | Géo |

### 3.3 Bureautique / tableur

| Format | S/C | Notes |
|--------|-----|-------|
| `xlsx` | S/C | Livré (FT-22) : `sheet` / multi-ports |
| `xls` | S/(C) | Livré lecture (calamine) |
| `xlsm` | S | Macros — prudence sécu |
| `ods` | S/C | Livré lecture (calamine) |
| `numbers` | S | Apple — rare |

### 3.4 Analytique / colonnes

| Format | S/C | Notes |
|--------|-----|-------|
| `parquet` | S/C | Livré (FT-22) : colonnes stringifiées |
| `avro` | S/C | Livré v0 (FT-44) |
| `orc` | S/C | |
| `feather` / `arrow_ipc` | S/C | |
| `delta` | S/C | Table + log (besoin FS compatible) |
| `iceberg` | S/C | + catalog |
| `hudi` | S/C | |

### 3.5 Binaire / sérialisation

| Format | S/C | Notes |
|--------|-----|-------|
| `msgpack` | S/C | |
| `cbor` | S/C | |
| `protobuf` | S/C | + schéma `.desc` / registry |
| `thrift` | S/C | Rare |
| `pickle` | — | **Éviter** (sécu) |
| `bson` | S/C | Proche Mongo |
| `ion` | S/C | Amazon Ion |
| `excel_binary` `.xlsb` | S | Airbyte le liste |
| `binary` / `passthrough` | S/C | Copie opaque (ADF Binary) |
| `ebcdic` / cobol copybook | S/C | Mainframe |

### 3.6 Documents / rapports (souvent **C seule**)

| Format | S | C | Notes |
|--------|---|---|-------|
| `pdf` | OCR hors scope | **générateur** | Livré v0 cible (FT-50) ; Source OCR hors scope |
| `docx` | extract limité | générateur | |
| `rtf` / `odt` | | générateur | |
| `html_report` | | générateur | |
| `pptx` | | générateur | ROI faible |

### 3.7 Compression (couche, pas format métier)

`none` · `gzip` · `gz` · `zip` · `bzip2` · `xz` · `lz4` · `snappy` · `zstd` · `7z`

---

## 4. B — Bases relationnelles (SQL)

| Connecteur | S/C | Notes |
|------------|-----|-------|
| **postgresql** | S/C | Livré v0 (FT-27) : table/query + INSERT |
| **mysql** / **mariadb** | S/C | Livré v0 `mysql` (FT-29) ; MariaDB via même type |
| **sqlite** | S/C | Livré v0 (FT-29) : fichier DB |
| **sqlserver** / **azure_sql** / **azure_sql_mi** | S/C | Livré v0 `sqlserver` (FT-31) ; Azure SQL wire via même type |
| **oracle** | S/C | |
| **db2** | S/C | |
| **sap_hana** | S/C | |
| **sap_table** / BW Open Hub / MDX | S | SAP |
| **teradata** | S/C | |
| **vertica** | S/C | |
| **greenplum** | S/C | |
| **cockroachdb** | S/C | Postgres-wire |
| **tidb** | S/C | MySQL-wire |
| **singlestore** | S/C | |
| **clickhouse** | S/C | OLAP |
| **duckdb** | S/C | Livré v0 (FT-31) : fichier DB local |
| **crate** | S/C | |
| **access** (MDB/ACCDB) | S/C | Via ODBC souvent |
| **informix** | S/C | |
| **sybase** / ASE | S | |
| **netezza** | S | |
| **presto** / **trino** | S | Query engine |
| **hive** / **spark_sql** / **impala** | S | |
| **amazon_rds_*** | S/C | Variantes hébergées |
| **supabase** / **neon** / **planetscale** | S/C | Postgres/MySQL managés |
| **odbc** générique | S/C | Catch-all desktop/legacy |
| **jdbc** générique | S/C | Si runtime JVM/bridge |

Opérations typiques : table, requête SQL, schema introspect, truncate/append/upsert,
pre/post SQL, CDC (wal/binlog) en évolution.

---

## 5. C — NoSQL, caches, search, graphes

| Connecteur | S/C | Notes |
|------------|-----|-------|
| **mongodb** / **mongodb_atlas** | S/C | Livré v0 (FT-28) : find + insert_many |
| **cosmosdb_nosql** / **cosmosdb_mongo** | S/C | Azure |
| **cassandra** | S/C | Livré v0 (FT-49) : CQL SELECT/INSERT |
| **couchbase** | S | |
| **couchdb** | S/C | |
| **dynamodb** | S/C | |
| **firestore** / **firebase** | S/C | |
| **redis** | S/C | Livré v0 (FT-28) : keys/hgetall/lrange/get + set/rpush |
| **redis_streams** | S/C | Aussi messaging |
| **memcached** | S/C | |
| **elasticsearch** / **opensearch** | S/C | Livré v0 ES (FT-28) ; OpenSearch FT-49 (miroir) |
| **solr** | S/C | |
| **azure_cognitive_search** | C | Index sink |
| **neo4j** | S/C | Livré v0 (FT-49) : Cypher read gate + UNWIND write |
| **amazon_neptune** | S/C | |
| **hbase** | S | |
| **influxdb** / **timescaledb** / **questdb** | S/C | Time-series |
| **pinecone** / **weaviate** / **qdrant** / **milvus** | S/C | Vecteurs |

---

## 6. D — Warehouses & lakes

| Connecteur | S/C | Notes |
|------------|-----|-------|
| **snowflake** | S/C | |
| **bigquery** | S/C | |
| **redshift** | S/C | |
| **databricks** / **databricks_lakehouse** | S/C | |
| **synapse** / **fabric_warehouse** / **fabric_lakehouse** | S/C | Microsoft |
| **azure_data_explorer** (Kusto) | S/C | |
| **athena** | S | Sur S3 |
| **delta_lake** | S/C | |
| **iceberg** (+ Glue/Nessie/Hive catalog) | S/C | |
| **hudi** | S/C | |

---

## 7. E — Protocoles & API génériques

| Connecteur | S/C | Notes |
|------------|-----|-------|
| **http** / **rest** | S/C | Livré v0 `http` (FT-30) : GET + POST/PUT/PATCH JSON |
| **graphql** | S/C | Livré v0 (FT-47) ; introspection + subscription WS (FT-55) |
| **grpc** | S/C | |
| **odata** | S | ADF Generic OData |
| **soap** / **wsdl** | S/C | Legacy entreprise |
| **webhook** (inbound) | S | Déclencheur + payload |
| **webhook_outbound** | C | Push HTTP |
| **openapi** (généré) | S/C | Builder depuis spec |
| **graphql_introspection** | S | Livré v0 via connecteur `graphql` (FT-55) |
| **graphql_subscription** | S | Livré v0 graphql-ws (FT-55) |
| **sse** / **websocket** | S | Streams |
| **graphql** | | |
| **json_rpc** | S/C | |
| **xml_rpc** | S/C | |
| **graphql** | | |
| **custom_sdk** / plugin WASM | S/C | Extensibilité BF |

Auth associée : none, basic, bearer, API key, OAuth2 (auth code / client credentials),
mTLS, AWS SigV4, Azure AD, Google service account, JWT signed.

---

## 8. F — Messaging & event streams

| Connecteur | S/C | Notes |
|------------|-----|-------|
| **kafka** | S/C | Livré v0 (FT-48) : poll / produce |
| **redpanda** | S/C | Kafka API |
| **pulsar** | S/C | |
| **rabbitmq** / **amqp** | S/C | Livré v0 (FT-48) : consume / publish |
| **activemq** | S/C | |
| **ibm_mq** | S/C | |
| **azure_service_bus** | S/C | |
| **azure_event_hubs** | S/C | |
| **amazon_sqs** | S/C | |
| **amazon_sns** | C | Pub |
| **amazon_kinesis** | S/C | |
| **google_pubsub** | S/C | |
| **nats** / **nats_jetstream** | S/C | |
| **mqtt** | S/C | IoT |
| **redis_pubsub** / **redis_streams** | S/C | |
| **postgresql_listen_notify** | S | Trigger BF archive |
| **cdc_debezium** (pg/mysql/sqlserver/oracle/mongo) | S | Change data capture |

---

## 9. G — Email, calendrier, docs collaboratifs

| Connecteur | S/C | Notes |
|------------|-----|-------|
| **imap** | S | |
| **pop3** | S | |
| **smtp** | C | |
| **microsoft_graph_mail** | S/C | |
| **gmail** / **google_workspace** | S/C | |
| **google_sheets** | S/C | Très demandé automation |
| **excel_online** | S/C | |
| **airtable** | S/C | |
| **notion** | S/C | |
| **baserow** / **nocodb** | S/C | |
| **confluence** | S/C | |
| **sharepoint_lists** | S/C | |
| **calendars** (Google / Outlook) | S/C | |
| **slack** / **teams** / **discord** / **telegram** | S/C | Notifs + parfois data |

---

## 10. H — SaaS métier (échantillon représentatif)

Impossible de tout lister (Airbyte 600+, n8n 2000+) ; catégories + exemples
fréquents. Implémentation = connecteur dédié **ou** REST générique + presets.

### CRM / Sales
Salesforce · HubSpot · Dynamics 365 / CRM · Pipedrive · Freshsales · Zoho CRM ·
Copper · Close · Intercom (mix support)

### Support / ITSM
Zendesk · Freshdesk · ServiceNow · Jira Service Management · Freshservice ·
Help Scout · Gorgias

### Marketing / Ads / Analytics
HubSpot Marketing · Mailchimp · SendGrid · Braze · Marketo · Eloqua ·
Google Ads · Facebook/Meta Marketing · LinkedIn Ads · TikTok Ads ·
Google Analytics 4 · Adobe Analytics · Mixpanel · Amplitude · Segment ·
Adjust · AppsFlyer

### E‑commerce / Paiements
Shopify · WooCommerce · Magento / Adobe Commerce · BigCommerce · PrestaShop ·
Stripe · PayPal · Adyen · Square · Klarna

### Finance / Comptabilité
QuickBooks · Xero · Exact · Sage · NetSuite · Tipalti · Bill.com ·
Alpha Vantage / market data APIs

### ERP / Supply
SAP (C4C, ECC, S/4 via APIs) · Oracle ERP · Microsoft Business Central ·
Odoo · ERPNext

### Productivité / Projet
Jira · Asana · Trello · Monday · ClickUp · Linear · Aha · Productboard ·
GitHub · GitLab · Bitbucket · Azure DevOps

### RH / Payroll
Workday · BambooHR · Personio · Factorial · ADP (API)

### Data / Enrichissement
Clearbit · Apollo · ZoomInfo · Census · Hightouch (reverse ETL style)

### Autres fréquents
Twilio · MessageBird · DocuSign · Dropbox Sign · Typeform · SurveyMonkey ·
Calendly · Zoom · Webex · Cloudflare · AWS CloudTrail · Datadog (export) ·
PagerDuty · Opsgenie

---

## 11. I — Déclencheurs (lancent un run)

| Trigger | Notes |
|---------|-------|
| **manual** | UI / API — livré |
| **schedule** / cron | |
| **webhook** HTTP inbound | |
| **filesystem_watch** | nouveau fichier |
| **s3_event** / cloud storage event | |
| **queue_consume** | Kafka/SQS/… |
| **db_notify** / CDC event | |
| **email_receive** | IMAP poll |
| **api_run** | déjà partiel |

---

## 12. J — Sorties document / générateurs

| Cible | Notes |
|-------|-------|
| **pdf_report** | Générateur PDF (template) — demandé produit |
| **docx_report** | |
| **html_report** | |
| **email_send** (SMTP/Graph) | Corps + pièces jointes |
| **printer** / IPP | Niche |
| **fax** | Legacy |

---

## 13. K — Transverse (à prévoir dans chaque connecteur)

| Sujet | Options typiques |
|-------|------------------|
| Auth | voir §7 |
| TLS | require / verify-full / trust_cert opt-in (FT-09) |
| Proxy / egress allowlist | SSRF |
| Pagination | offset, cursor, link header |
| Rate limit | |
| Retry / backoff | |
| CDC vs full / incremental | |
| Schema drift | fail / warn |
| Batch vs stream | |

---

## 14. BorderFlow — état vs ambition

| Zone | État actuel | Prochaine logique produit |
|------|-------------|---------------------------|
| Fichier file/ftp/sftp/s3/gcs/azure_blob | + Delta time-travel FT-83 | — |
| SQL / warehouses | + Azure SQL FT-79 | — |
| NoSQL | DynamoDB/Gremlin FT-57 | — |
| HTTP/REST + SaaS | + SF CDC + Sheets preset FT-82/84 | — |
| Email | IMAP/SMTP FT-80/81 | — |
| GraphQL | FT-47 + FT-55 | — |
| Webhook / Ops | Alertes + drift/rétention FT-76/77 | — |
| Schedule | FT-38/46/54 | — |
| Messaging | Kafka EOS + Registry UI FT-72/73 | — |

Archive MVP historique : REST, PostgreSQL, MySQL, MongoDB, SQLite, CSV/Excel/JSON/XML
puis S3, Snowflake, BigQuery, Email, scraping, Kafka…

---

## 15. Comment utiliser ce catalogue

1. Choisir une **famille** (A→J), pas 200 SaaS d’un coup.
2. Pour fichiers : séparer **connecteur transport** et **format**.
3. Pour SaaS : préférer **REST générique + templates** avant N connecteurs maison.
4. PDF = **J** (générateur), pas un format tabulaire A.

Document formats détaillé antérieur : [`recherche-formats-io.md`](recherche-formats-io.md).

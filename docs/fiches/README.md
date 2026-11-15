# Fiches techniques BorderFlow

Contrats modulaires pour le rebuild. Remplacent le monolithe
`archive/spec-integrateur-v2.md`.

## Convention

- Fichier : `NN-slug.md` — titre interne `FT-NN`
- Template : skill `fiche-technique`
- Statut `ready` = critères d’acceptation testables

## Index

| FT | Fichier | Domaine | Owner |
|----|---------|---------|-------|
| 00 | [00-architecture.md](00-architecture.md) | Architecture globale | Architecte |
| 01 | [01-auth-rbac.md](01-auth-rbac.md) | Auth & RBAC | Backend |
| 02 | [02-tenancy-hierarchy.md](02-tenancy-hierarchy.md) | Org / workspace / projet | Backend |
| 03 | [03-connections-secrets.md](03-connections-secrets.md) | Connexions & secrets | Backend |
| 04 | [04-pipelines-templates.md](04-pipelines-templates.md) | Pipelines / templates | Backend + Frontend |
| 05 | [05-engine-runtime.md](05-engine-runtime.md) | Moteur (**EvalUserCode + ExecutePipeline trivial**) | Engine |
| 06 | [06-nodes-connectors.md](06-nodes-connectors.md) | Nœuds & connecteurs | Engine + Frontend |
| 07 | [07-execution-ops.md](07-execution-ops.md) | Exécutions & ops (API + modèle) | Backend (+ Engine) |
| 08 | [08-studio-frontend.md](08-studio-frontend.md) | Studio web | Frontend |
| 09 | [09-security-baseline.md](09-security-baseline.md) | Baseline sécurité | Architecte |
| 10 | [10-deploy-dev.md](10-deploy-dev.md) | Deploy / dev local | Architecte |
| 11 | [11-modules-edition.md](11-modules-edition.md) | Édition & complétion modules | Frontend + Engine |
| 12 | [12-module-editor-shell.md](12-module-editor-shell.md) | Shell édition module (bandeaux + popup) | Frontend |
| 13 | [13-historique-flux-studio.md](13-historique-flux-studio.md) | Historique exécutions du flux (studio) | Frontend |
| 14 | [14-ops-historique-global.md](14-ops-historique-global.md) | Ops : historique global | Frontend |
| 15 | [15-campagne-tests-executions.md](15-campagne-tests-executions.md) | Campagne tests masse / erreurs / perf | QA |
| 16 | [16-campagne-durcie.md](16-campagne-durcie.md) | Campagne durcie + P3 multi-lang (**implemented**) | QA |
| 17 | [17-dettes-produit-studio.md](17-dettes-produit-studio.md) | Petites dettes produit studio (**implemented**) | Frontend |
| 18 | [18-studio-module-ux-pass.md](18-studio-module-ux-pass.md) | Passe UX édition modules (**implemented**) | Frontend |
| 19 | [19-filtre-langages-editeur.md](19-filtre-langages-editeur.md) | Filtre : langages + éditeur (**v0 expr+JS+Py**) | Frontend + Engine |
| 20 | [20-incoming-join-prefix.md](20-incoming-join-prefix.md) | Entrants run + préfixe join (**implemented**) | Backend + Frontend |
| 21 | [21-script-runtime.md](21-script-runtime.md) | Script row/batch (**v0 JS+Py engine**) | Engine + Backend |
| 22 | [22-io-formats-connecteur.md](22-io-formats-connecteur.md) | Formats I/O connecteur (**implemented**) | Frontend + Backend |
| 23 | [23-app-shell-onglets-flux.md](23-app-shell-onglets-flux.md) | Shell app : rail + onglets flux | Frontend |
| 24 | [24-backlog-prochaines-slices.md](24-backlog-prochaines-slices.md) | Backlog prochaines slices | Product + Archi |
| 25 | [25-rust-user-runtime.md](25-rust-user-runtime.md) | Runtime Rust utilisateur (**implemented**) | Engine + Backend |
| 26 | [26-audit-v0.md](26-audit-v0.md) | Audit v0 complet (rapport) | QA + Archi + Sécu |
| 27 | [27-connector-postgresql.md](27-connector-postgresql.md) | Connecteur PostgreSQL (**v0**) | Backend + Frontend |
| 28 | [28-connectors-nosql-v0.md](28-connectors-nosql-v0.md) | MongoDB + Redis + Elasticsearch (**v0**) | Backend + Frontend |
| 29 | [29-connectors-mysql-sqlite.md](29-connectors-mysql-sqlite.md) | MySQL + SQLite (**v0**) | Backend + Frontend |
| 30 | [30-connector-http.md](30-connector-http.md) | HTTP / REST (**v0**) | Backend + Frontend |
| 31 | [31-connectors-sqlserver-duckdb.md](31-connectors-sqlserver-duckdb.md) | SQL Server + DuckDB (**v0**) | Backend + Frontend |
| 32 | [32-connector-s3.md](32-connector-s3.md) | S3 / object storage (**v0**) | Backend + Frontend |
| 33 | [33-http-oauth2-client-credentials.md](33-http-oauth2-client-credentials.md) | HTTP OAuth2 client_credentials (**v0**) | Backend + Frontend |
| 34 | [34-webhook-inbound.md](34-webhook-inbound.md) | Webhook inbound (**v0**) | Backend + Frontend |
| 35 | [35-connector-oracle.md](35-connector-oracle.md) | Oracle (**v0**, feature Instant Client) | Backend + Frontend |
| 36 | [36-harden-connectors-triggers.md](36-harden-connectors-triggers.md) | Durcir triggers + smokes (**v0**) | Backend + QA |
| 37 | [37-connector-gcs.md](37-connector-gcs.md) | GCS (**v0**) | Backend + Frontend |
| 38 | [38-flow-schedules.md](38-flow-schedules.md) | CRON / schedules (**v0**) | Backend + Frontend |
| 39 | [39-http-pagination.md](39-http-pagination.md) | HTTP pagination (**v0**) | Backend + Frontend |
| 40 | [40-http-oauth-pkce.md](40-http-oauth-pkce.md) | OAuth auth code + PKCE (**v0**) | Backend + Frontend |
| 41 | [41-http-saas-presets.md](41-http-saas-presets.md) | Presets SaaS REST (**v0**) | Backend + Frontend |
| 42 | [42-connectors-snowflake-bigquery.md](42-connectors-snowflake-bigquery.md) | Snowflake + BigQuery (**v0**) | Backend + Frontend |
| 43 | [43-confiance-smokes.md](43-confiance-smokes.md) | Confiance / smokes (**v0**) | Backend + QA |
| 44 | [44-format-avro.md](44-format-avro.md) | Format Avro (**v0**) | Backend + Frontend |
| 45 | [45-webhook-hmac.md](45-webhook-hmac.md) | Webhook HMAC + replay (**v0**) | Backend + Frontend |
| 46 | [46-ops-schedules.md](46-ops-schedules.md) | Ops schedules (**v0**) | Frontend + Backend |
| 47 | [47-connector-graphql.md](47-connector-graphql.md) | GraphQL (**v0**) | Backend + Frontend |
| 48 | [48-connectors-kafka-rabbitmq.md](48-connectors-kafka-rabbitmq.md) | Kafka + RabbitMQ (**v0**) | Backend + Frontend |
| 49 | [49-connectors-nosql-suite.md](49-connectors-nosql-suite.md) | OpenSearch + Cassandra + Neo4j (**v0**) | Backend + Frontend |
| 50 | [50-format-pdf.md](50-format-pdf.md) | PDF cible (**v0**) | Backend + Frontend |
| 51 | [51-confiance-campagne.md](51-confiance-campagne.md) | Confiance campagne suite (**v0**) | QA + Backend |
| 52 | [52-schema-registry-avro.md](52-schema-registry-avro.md) | Schema Registry + Avro wire (**v0**) | Backend |
| 53 | [53-webhook-hmac-multi.md](53-webhook-hmac-multi.md) | HMAC multi-algo + journal ingest (**v0**) | Backend + Frontend |
| 54 | [54-ops-schedules-calendar.md](54-ops-schedules-calendar.md) | Ops schedules calendrier (**v0**) | Frontend |
| 55 | [55-graphql-introspection-subscriptions.md](55-graphql-introspection-subscriptions.md) | GraphQL introspection + subscriptions (**v0**) | Backend + Frontend |
| 56 | [56-messaging-advanced.md](56-messaging-advanced.md) | Kafka / Rabbit at-least-once (**v0**) | Backend |
| 57 | [57-dynamodb-gremlin.md](57-dynamodb-gremlin.md) | DynamoDB + Gremlin (**v0**) | Backend |
| 58 | [58-pdf-templates.md](58-pdf-templates.md) | PDF templates (**v0**) | Backend |
| 59 | [59-connector-redshift.md](59-connector-redshift.md) | Redshift (**v0**) | Backend |
| 60 | [60-connector-databricks.md](60-connector-databricks.md) | Databricks SQL (**v0**) | Backend |
| 61 | [61-connector-athena.md](61-connector-athena.md) | Athena Source (**v0**) | Backend |
| 62 | [62-delta-iceberg.md](62-delta-iceberg.md) | Delta + Iceberg (**v0**) | Backend |
| 63 | [63-salesforce-hubspot.md](63-salesforce-hubspot.md) | Salesforce + HubSpot (**v0**) | Backend |
| 64 | [64-connector-slack.md](64-connector-slack.md) | Slack (**v0**) | Backend |
| 65 | [65-confiance-smokes-reels.md](65-confiance-smokes-reels.md) | Smokes campagne helper (**v0**) | QA |
| 66 | [66-redshift-unload-copy.md](66-redshift-unload-copy.md) | Redshift UNLOAD/COPY (**v0**) | Backend |
| 67 | [67-athena-ctas.md](67-athena-ctas.md) | Athena CTAS (**v0**) | Backend |
| 68 | [68-databricks-unity.md](68-databricks-unity.md) | Databricks Unity (**v0**) | Backend |
| 69 | [69-salesforce-bulk.md](69-salesforce-bulk.md) | Salesforce Bulk 2.0 (**v0**) | Backend |
| 70 | [70-hubspot-batch.md](70-hubspot-batch.md) | HubSpot batch (**v0**) | Backend |
| 71 | [71-slack-events.md](71-slack-events.md) | Slack Events (**v0**) | Backend |
| 72 | [72-kafka-eos-dedupe.md](72-kafka-eos-dedupe.md) | Kafka EOS dedupe (**v0**) | Backend |
| 73 | [73-schema-registry-ui.md](73-schema-registry-ui.md) | Schema Registry Ops UI (**v0**) | Frontend |
| 74 | [74-delta-iceberg-log.md](74-delta-iceberg-log.md) | Delta/Iceberg log (**v0**) | Backend |
| 75 | [75-confiance-campagne-familles.md](75-confiance-campagne-familles.md) | Campagne formats (**v0**) | QA |
| 76 | [76-ops-alertes.md](76-ops-alertes.md) | Alertes Ops (**v0**) | Backend + Frontend |
| 77 | [77-schema-drift-retention.md](77-schema-drift-retention.md) | Drift + rétention (**v0**) | Backend + Frontend |
| 78 | [78-azure-blob.md](78-azure-blob.md) | Azure Blob (**v0**) | Backend |
| 79 | [79-azure-sql.md](79-azure-sql.md) | Azure SQL (**v0**) | Backend |
| 80 | [80-imap-source.md](80-imap-source.md) | IMAP Source (**v0**) | Backend |
| 81 | [81-smtp-cible.md](81-smtp-cible.md) | SMTP Cible (**v0**) | Backend |
| 82 | [82-google-sheets-preset.md](82-google-sheets-preset.md) | Sheets preset (**v0**) | Backend |
| 83 | [83-delta-iceberg-timetravel.md](83-delta-iceberg-timetravel.md) | Time-travel lake (**v0**) | Backend |
| 84 | [84-salesforce-cdc.md](84-salesforce-cdc.md) | SF CDC getUpdated (**v0**) | Backend |

## Ordre de lecture pour démarrer le dev

1. Vision : [`../vision.md`](../vision.md)
2. FT-00 → FT-09 → FT-10
3. Première slice : FT-01 (+ health de FT-00 / FT-10)
4. Studio modules : FT-06 → [FT-11](11-modules-edition.md) → [FT-12](12-module-editor-shell.md) → [FT-18](18-studio-module-ux-pass.md)
5. Complétion FT-18 runtime : [FT-20](20-incoming-join-prefix.md) → [FT-22](22-io-formats-connecteur.md) → [FT-19](19-filtre-langages-editeur.md) → [FT-21](21-script-runtime.md) — **v0 code livré** ; voir « État livré » / coches dans chaque fiche
6. Engine isolé : [FT-05](05-engine-runtime.md) — EvalUserCode + pipeline trivial ;
   reste = mTLS / connecteurs engine
7. Exécutions : [FT-07](07-execution-ops.md) → [FT-13](13-historique-flux-studio.md) + [FT-14](14-ops-historique-global.md)
8. Campagne : [FT-15](15-campagne-tests-executions.md) → [FT-16](16-campagne-durcie.md) (+ scénarios filter/script/formats restants)
9. Hygiene studio : [FT-17](17-dettes-produit-studio.md) (**done**)
10. Shell navigation : [FT-23](23-app-shell-onglets-flux.md)
11. Suite / priorisation : [FT-24](24-backlog-prochaines-slices.md) → P2
    ExecutePipeline ; Rust = [FT-25](25-rust-user-runtime.md) (**done**)
12. Audit v0 : [FT-26](26-audit-v0.md) + [`docs/audit/`](../audit/)
13. Connecteur SQL : [FT-27](27-connector-postgresql.md)
14. NoSQL v0 : [FT-28](28-connectors-nosql-v0.md)
15. MySQL / SQLite : [FT-29](29-connectors-mysql-sqlite.md)
16. HTTP / REST : [FT-30](30-connector-http.md)
17. SQL Server / DuckDB : [FT-31](31-connectors-sqlserver-duckdb.md)
18. S3 : [FT-32](32-connector-s3.md) → OAuth2 HTTP : [FT-33](33-http-oauth2-client-credentials.md)
    → webhook : [FT-34](34-webhook-inbound.md) → Oracle : [FT-35](35-connector-oracle.md)
19. Durcir → GCS → CRON → pagination → PKCE → presets → SF/BQ :
    [FT-36](36-harden-connectors-triggers.md) … [FT-42](42-connectors-snowflake-bigquery.md)
20. Suite FT-43…56 : confiance → Avro → HMAC → Ops schedules → calendrier Ops →
    GraphQL [FT-47](47-connector-graphql.md) / [FT-55](55-graphql-introspection-subscriptions.md) → Kafka/Rabbit → [FT-56](56-messaging-advanced.md) → NoSQL suite → PDF

## Hors v0

Desktop Tauri, marketplace plugins, collab temps réel, facturation SaaS,
intégration « par intention » IA.

### Dette runtime / suite (détail → [FT-24](24-backlog-prochaines-slices.md))

- ~~Runtime **Rust** utilisateur~~ → [FT-25](25-rust-user-runtime.md) (**done**)
- ~~`ExecutePipeline` trivial + cancel mid-eval + mTLS~~ → [FT-05](05-engine-runtime.md)
- Campagne → [FT-16](16-campagne-durcie.md) (**done**)
- Builder assets `engine/guests/build.sh` si `.wasm` absents
- Polish P4 (CM6, versioning, …)

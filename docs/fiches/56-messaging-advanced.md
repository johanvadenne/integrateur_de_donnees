# FT-56 — Messaging avancé (Kafka / RabbitMQ)

- Statut: ready — **v0**
- Owner: Backend
- Liens : [FT-48](48-connectors-kafka-rabbitmq.md), [FT-52](52-schema-registry-avro.md)

## Objectif

Durcir la sémantique **at-least-once** des connecteurs messaging (produce / publish fiables, clés stables, persistance AMQP) sans viser exactly-once.

## Kafka (rskafka)

- **Sémantique** : produce = **at-least-once** (retry relance possible → doublons côté consumer). Pas de transactions ni idempotent producer Kafka côté client.
- **Clé message** : colonne tabulaire `key` ou `idempotent_key_field` (nom de colonne) → en-tête record Kafka pour dédup / ordre par clé côté appli.
- **Compression** : config `compression` (`snappy` défaut, `gzip`|`lz4`|`zstd`|`none`) passée à `produce`.
- **Acks** : producteur Java `acks=all` non exposé par rskafka v0.5 — broker par défaut ; documenté comme limite.
- **Avro wire** : voir [FT-52](52-schema-registry-avro.md) (`value_format=avro`).

## RabbitMQ (lapin)

- **Publisher confirms** : `confirm_select` + attente `.await` sur chaque publish.
- **File** : `queue_declare` **durable** (config `durable`, défaut `true`) en lecture et avant publish (exchange vide → routing_key = file).
- **Persistance** : `BasicProperties` `delivery_mode=2` (messages persistés si file durable).

## Critères

- [x] Kafka produce avec compression configurable
- [x] `idempotent_key_field` optionnel
- [x] Rabbit confirms + delivery_mode 2 + file durable (publish)
- [x] Fiche + backlog FT-24

## Hors scope

Exactly-once Kafka, exchange declare typé, quorum streams.
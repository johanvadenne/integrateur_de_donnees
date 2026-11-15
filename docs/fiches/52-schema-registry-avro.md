# FT-52 — Schema Registry + Avro logical / Kafka wire

- Statut: ready — **v0**
- Owner: Backend
- Liens : [FT-44](44-format-avro.md), [FT-48](48-connectors-kafka-rabbitmq.md), [FT-56](56-messaging-advanced.md)

## Objectif

Client Registry Confluent HTTP + wire Avro Kafka (`value_format=avro`).

## Critères

- [x] `schema_registry` GET by id / subject+version + register
- [x] wrap/unwrap Confluent wire (magic + id + payload)
- [x] Kafka Source/Cible `value_format=avro|json`
- [x] Logical types → string tabular (normalisation JSON)

## Hors scope

Multi-registry, Protobuf/JSON Schema.

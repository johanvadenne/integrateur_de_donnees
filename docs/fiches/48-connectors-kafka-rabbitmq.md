# FT-48 — Kafka + RabbitMQ

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [catalogue](../catalogue-connecteurs-formats.md), [FT-56](56-messaging-advanced.md), [FT-52](52-schema-registry-avro.md)

## Objectif

Sources / cibles messaging : Kafka (rskafka) et RabbitMQ (lapin).

## Critères

- [x] `kafka` : brokers, topic ; poll batch → tabular ; produce rows
- [x] `rabbitmq` : host/vhost/queue ; consume N ; publish
- [x] Smokes env `BORDERFLOW_KAFKA_SMOKE` / `BORDERFLOW_RABBITMQ_SMOKE`
- [x] FE types + IoPanel topic/queue

## Hors scope

Exactly-once Kafka ; voir [FT-52](52-schema-registry-avro.md) (Avro wire) et [FT-56](56-messaging-advanced.md) (at-least-once / persistance).

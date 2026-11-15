# FT-72 — Kafka EOS pragmatique

- Statut: ready — **v0**
- Owner: Backend
- Liens : [FT-48](48-connectors-kafka-rabbitmq.md), [FT-56](56-messaging-advanced.md)

## Critères

- [x] `eos_mode=dedupe` produce clé obligatoire
- [x] Store TTL mémoire offset/key
- [x] Doc : pas de transactions EOS broker (rskafka)

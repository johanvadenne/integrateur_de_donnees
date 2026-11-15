# FT-49 — NoSQL suite (OpenSearch, Cassandra, Neo4j)

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-28](28-connectors-nosql-v0.md), [catalogue](../catalogue-connecteurs-formats.md)

## Objectif

Étendre le trio NoSQL : OpenSearch (miroir ES), Cassandra (scylla), Neo4j (neo4rs).

## Critères

- [x] `opensearch` miroir Elasticsearch
- [x] `cassandra` CQL SELECT/INSERT (gate SELECT en Source)
- [x] `neo4j` Cypher lecture gate + write UNWIND
- [x] Smokes env optionnels
- [x] FE types + IoPanel

## Hors scope

Gremlin, DynamoDB.

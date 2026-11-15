# FT-47 — Connecteur GraphQL

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-30](30-connector-http.md), [catalogue](../catalogue-connecteurs-formats.md)

## Objectif

Type dédié `graphql` : POST `{ query, variables }` → JSON → tabular ; auth bearer/basic ; SSRF.

## Critères

- [x] Module `graphql_conn` + wire connections / runner / test
- [x] IoPanel query / mutation + items_path + variables
- [x] FE création connexion endpoint

## Suite

Introspection + subscriptions → [FT-55](55-graphql-introspection-subscriptions.md).

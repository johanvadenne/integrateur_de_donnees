# FT-55 — GraphQL introspection + subscriptions

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-47](47-connector-graphql.md), [FT-09](09-security-baseline.md), [catalogue](../catalogue-connecteurs-formats.md)

## Objectif

Compléter le connecteur GraphQL : introspection de schéma (studio) et lectures **subscription** via WebSocket `graphql-ws`.

## Critères

- [x] `graphql_conn::introspect` + résumé types/champs JSON → tabulaire
- [x] `POST …/connections/{id}/read` : `operation=introspect` ou `query=__introspect__`
- [x] Subscriptions : `mode=subscription` ou query `subscription …` → ws/wss dérivé de l’endpoint HTTP
- [x] SSRF : `egress::validate_outbound_url` (HTTP + ws dérivé)
- [x] IoPanel : bouton Introspect + case subscription
- [x] Runner : propage `mode` nœud → merged

## Hors scope

- Protocole Apollo `subscriptions-transport-ws` legacy
- UI explorateur de schéma riche (graphe)
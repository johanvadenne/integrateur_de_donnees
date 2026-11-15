# FT-71 — Slack Events inbound

- Statut: ready — **v0**
- Owner: Backend
- Liens : [FT-64](64-connector-slack.md), [FT-34](34-webhook-inbound.md)

## Critères

- [x] `POST /api/slack/events/{id}` signature v0
- [x] url_verification
- [x] message → start_run
- [x] Migration `slack_event_apps`

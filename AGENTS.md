# Agents BorderFlow

Rôles pour le rebuild. Chaque agent lit les skills listés avant d'agir.

## Product

- Mission : vision, README, priorisation des slices.
- Skills : `product-vision`
- Sources : `docs/vision.md`, `archive/retour_test_*.md`

## Architecte

- Mission : fiches techniques, contrats entre services, ADR courts.
- Skills : `fiche-technique`, `archive-mine`, `security-baseline`
- Sources : `docs/fiches/`, `archive/spec-integrateur-v2.md`, `archive/analyse/`

## Backend

- Mission : API Rust (Actix), auth, persistance, orchestration.
- Skills : `feature-slice`, `scaffold-stack`, `archive-mine`, `security-baseline`
- Fiches : FT-00, FT-01, FT-02, FT-03, FT-04, FT-07, FT-09, FT-10, FT-11

## Engine

- Mission : moteur Wasmtime, gRPC, connecteurs, sandbox.
- Skills : `feature-slice`, `scaffold-stack`, `archive-mine`, `security-baseline`
- Fiches : FT-05, FT-06, FT-07, FT-09, FT-11

## Frontend

- Mission : SvelteKit web — studio, ops, admin (pas Tauri).
- Skills : `ux-frontend`, `feature-slice`, `scaffold-stack`, `archive-mine`, `security-baseline`
- Fiches : FT-08, FT-04, FT-07, FT-11, FT-12, FT-13, FT-14, FT-23 + retours UX archive

## QA

- Mission : vérifs locales, smoke, non-régression, campagne exécutions.
- Skills : `verify-local`, `audit-v0`, `security-baseline`
- Fiches : FT-10, FT-11, FT-12, FT-13, FT-14, FT-15 + critères d'acceptation de la slice
- Campagne : `tests/campaign/run_ft15.sh`

---
name: audit-v0
description: >-
  Orchestrate a full BorderFlow v0 audit: FT gap, security, verify-local,
  bugs, UX, supply-chain, final report. Use when the user asks for audit
  complet, audit v0, or full stack audit A+B+C+D.
---

# audit-v0 — Orchestrateur

Stack figée (hors E wishlist) :

- **A** : security-baseline, archive-mine, ux-frontend, fiche-technique, product-vision
- **B** : verify-local, audit-v0 (ce skill)
- **C** : `/review-security`, `/review-bugbot` (subagents Cursor)
- **D** : rust-review, differential-review, insecure-defaults,
  supply-chain-risk-auditor, api-smoke-testing, writing-tests,
  visual-qa-testing, accessibility-auditing, codebase-onboarding,
  architecture-decision-records

## Ordre d’exécution (obligatoire)

1. **Carte** — codebase-onboarding + fiche-technique → livré / partiel / doc-only
2. **Sécu** — security-baseline + archive-mine + insecure-defaults + rust-review
   + review-security
3. **Preuves** — verify-local + api-smoke-testing (+ campagne)
4. **Bugs** — review-bugbot + differential-review + worklist writing-tests
5. **UX** — ux-frontend + visual-qa-testing + accessibility-auditing
6. **Deps + ADR** — supply-chain-risk-auditor + architecture-decision-records
7. **Livrable** — `docs/fiches/26-audit-v0.md` + canvas synthèse

## Règles

- Catalogues connecteurs/formats = wishlist, pas FAIL de scope v0
- FT-24 = backlog, pas feature
- Chaque finding : sévérité (P0–P3), chemin, preuve, remediation 1 ligne
- Ne pas corriger en masse pendant l’audit sauf P0 trivial demandé

## Template rapport

Voir sections : Executive summary · Matrice FT · Sécu · Runtime · Bugs · UX ·
Supply-chain · ADR · Worklist priorisée.

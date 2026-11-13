---
name: fiche-technique
description: >-
  Rédige ou met à jour une fiche technique BorderFlow sous docs/fiches/.
  Use when creating or editing FT-XX docs, technical contracts, or acceptance criteria.
---

# Fiche technique

## Emplacement

`docs/fiches/` — index dans `docs/fiches/README.md`.

## Template (obligatoire)

```markdown
# FT-XX — Titre

- Statut: draft | ready
- Owner: Architecte | Backend | Engine | Frontend
- Liens archive: …

## Objectif
## Périmètre / Non-objectifs
## Concepts & modèle de données
## Contrats (API REST / gRPC / events UI)
## Règles métier & sécurité
## Critères d'acceptation
## Décisions ouvertes
## Références archive
```

## Règles

- Une fiche = un domaine. Assez précise pour coder une slice.
- Pas de copier-coller massif de `archive/spec-integrateur-v2.md`.
- Intégrer les leçons `archive/analyse/` et retours UX quand pertinent.
- Marquer `ready` seulement si critères d'acceptation testables.
- Mettre à jour l'index `docs/fiches/README.md` si nouvelle fiche.

## Avant rédaction

Lire le skill `archive-mine` pour extraire ce qu'il faut garder / éviter.

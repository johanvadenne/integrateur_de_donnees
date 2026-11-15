# FT-50 — PDF cible

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-22](22-io-formats-connecteur.md), [catalogue](../catalogue-connecteurs-formats.md)

## Objectif

Génération PDF simple (tableau → PDF) en format cible file-family ; pas de Source PDF.

## Critères

- [x] `encode_pdf` via `printpdf` dans `tabular.rs`
- [x] `parse_pdf` refuse (write-only)
- [x] `pdf` dans FILE_FAMILY + `WRITE_ONLY_FORMATS` FE
- [x] Test unitaire encode

## Hors scope

Templates riches, PDF/A, OCR lecture.

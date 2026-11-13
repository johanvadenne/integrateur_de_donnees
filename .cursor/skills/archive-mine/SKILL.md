---
name: archive-mine
description: >-
  Extrait leçons et pièges depuis archive/ sans reporter la dette.
  Use before implementing a feature or writing a fiche technique; when mining the old BorderFlow codebase.
---

# Archive mine

## But

Utiliser `archive/` comme **mémoire**, jamais comme code à reporter tel quel.

## Parcours

1. Identifier le domaine (auth, moteur, studio, connecteurs…).
2. Lire la fiche `docs/fiches/` correspondante si elle existe.
3. Scanner :
   - `archive/spec-integrateur-v2.md` (intention)
   - `archive/analyse/` (sécurité, UX, perf — surtout ce qu'il ne faut pas reproduire)
   - `archive/retour_test_*.md` (attentes produit)
   - code `archive/integrateur-*` seulement pour comprendre un pattern utile
4. Produire un résumé court : **garder / éviter / à redécider**.

## Interdits

- Copier des handlers/composants entiers « pour aller plus vite ».
- Ignorer les findings Critiques/Élevés de `archive/analyse/`.
- Modifier des fichiers sous `archive/` (lecture seule).

## Sortie attendue

Liste à puces : décisions reprises, dettes à ne pas reporter, liens fichiers archive.

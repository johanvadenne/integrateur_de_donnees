# UX frontend — référence

Charger seulement si besoin de détail.

## Cadres publics (pour approfondir)

- Nielsen Norman Group — 10 usability heuristics
- Laws of UX (Jon Yablonski) — Hick, Fitts, Miller, Jakob, Doherty, Gestalt…
- Don’t Make Me Think (Steve Krug) — évidence > documentation
- Apple Human Interface Guidelines — progressive disclosure, clarté
- Material Design — primary action, hierarchy, motion utile
- GOV.UK Design System — une chose par page, labels clairs

Ne pas citer ces noms dans l’UI. S’en servir comme boussole de conception.

## Anti-patterns v2 (archive)

Sources : `archive/ux-analyse.md`, `ux-analyse-2.md`,
`archive/analyse/14-ux-disposition.md`, `archive/analyse/02-fonctionnalite-ux.md`,
`archive/retour_test_01.md` … `06.md`.

1. Pas de système d’espacement / largeurs → sensation maladroite
2. État actif différent sur chaque surface
3. Shell dupliqué (studio / ops / admin)
4. Nav par ressource qui mélange construire / superviser / admin
5. Canvas étranglé + toolbar surchargée + config en double domicile
6. Dirty non protégé
7. Modale unique trop étroite pour JSON / mapping
8. Bibliothèque de nœuds explosive (1 type = 1 connecteur)

## Attendus utilisateur (synthèse)

- Grille + snap ; logos sur nœuds ; draft visible
- Confirm quitter / refresh si mods
- Org/workspace toujours en header
- Publish visible ; pas supprimer si publié / dépendances
- Erreurs d’import visibles près de l’action

## Rebuild

Implémenter dans `frontend/` avec tokens `app.css`.  
Ne pas reporter `archive/integrateur-frontend/` tel quel.

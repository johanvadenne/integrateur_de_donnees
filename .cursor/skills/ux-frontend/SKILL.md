---
name: ux-frontend
description: >-
  UX du frontend BorderFlow : heuristiques classiques + règles produit
  (UI simple, zéro prose inutile, icônes/boutons qui se suffisent).
  Use when designing, building, or reviewing any frontend UI, layout,
  component, dialog, form, canvas, or FT-08 work.
---

# UX frontend — BorderFlow

Lire ce skill **avant** toute UI dans `frontend/`.

Complément anti-patterns v2 : [reference.md](reference.md).

---

## Touche BorderFlow (priorité absolue)

**UX simple.** Pas de description, pas de paragraphe d’aide, pas de sous-titre
explicatif si un contrôle peut porter le sens.

- Un **bouton**, un **lien** ou une **icône** doit tout dire.
- Libellé court (1–3 mots) ou icône seule + `title` / `aria-label`.
- Si tu dois expliquer l’UI par du texte → le design a échoué : simplifier
  l’action, pas allonger la copie.
- Agréable à regarder : rythme, contraste, alignement, respiration — pas de
  surcharge visuelle pour « faire pro ».

Test rapide : *en coupant tout le texte d’aide, est-ce que l’écran reste
évident ?* Si non, retravailler les contrôles, pas ajouter une phrase.

---

## Socle public (références connues)

S’inspirer de ces cadres ; les appliquer en **gestes concrets**, pas en jargon.

### Nielsen — 10 heuristiques (condensé)

| # | Heuristique | En pratique ici |
|---|-------------|-----------------|
| 1 | Visibilité du statut | Dirty, running, publié = indicateur visible (puce, icône, couleur) |
| 2 | Correspondance monde réel | Vocabulaire métier (connexion, flux, exécution), pas jargon technique UI |
| 3 | Contrôle & liberté | Undo, Annuler, quitter avec confirm si dirty |
| 4 | Cohérence & standards | Mêmes patterns partout (shell, états actifs, modales) |
| 5 | Prévention d’erreurs | Bloquer suppressions impossibles ; valider avant submit |
| 6 | Reconnaissance > rappel | Icônes + labels courts ; pas de procédures à mémoriser |
| 7 | Flexibilité | Raccourcis pour experts ; UI principale simple |
| 8 | Design minimaliste | Moins de chrome, plus de contenu utile (surtout le canvas) |
| 9 | Aider à récupérer des erreurs | Message d’erreur actionnable, près du contrôle fautif |
| 10 | Aide | Préférer UI évidente ; aide longue = dernier recours |

### Laws of UX (sélection)

- **Hick** — moins de choix visibles → décisions plus rapides (regrouper, progressive disclosure)
- **Fitts** — cibles importantes = assez grandes / accessibles (Exécuter, Sauver)
- **Miller** — pas 12 actions à plat dans une toolbar ; regrouper
- **Jakob** — patterns familiers (modale, header contexte, liste → détail)
- **Prägnanz (Gestalt)** — regrouper ce qui va ensemble ; aligner ; contraste pour séparer
- **Doherty** — feedback immédiat (< ~400 ms perçu) : spinner, état disabled, toast court

### Autres ancrages utiles

- **Progressive disclosure** (Apple HIG / Material) — l’essentiel d’abord ; le détail au clic / panneau
- **Recognition over recall** — catalogue nœuds par icône, pas par doc
- **One primary action** par vue (Material / gov.uk) — un accent plein max
- **Don’t make me think** (Krug) — chaque écran = une question évidente

Détails / liens : [reference.md](reference.md).

---

## Intentions produit

UI par **intention**, pas par table CRUD :

| Intention | Surfaces | Focus |
|-----------|----------|--------|
| Construire | Studio / canvas | Canvas dominant, chrome minimal |
| Superviser | Ops / exécutions | Liste → détail, statuts lisibles |
| Administrer | Settings, connexions | Formulaires courts, confirms |

---

## Règles d’interface (checklist permanente)

**Contenu & copie**
- [ ] Zéro paragraphe d’aide décoratif
- [ ] Bouton / lien / icône autosuffisant
- [ ] Empty states : une ligne max + une action

**Structure**
- [ ] Une intention dominante par écran
- [ ] Une action primaire visuelle
- [ ] Progressive disclosure pour le secondaire
- [ ] Shell / tokens cohérents (`frontend/src/app.css`)

**Feedback**
- [ ] Statut système visible (dirty, sync, run, erreur)
- [ ] Erreurs près du champ + recovery claire
- [ ] Confirm seulement si destructif ou perte de travail

**Studio**
- [ ] Une seule maison pour configurer un nœud
- [ ] Nœud = icône de rôle ; connexion = logo du type
- [ ] Panneaux redimensionnables ; canvas non étranglé

**Confiance**
- [ ] Pas de secrets en clair / localStorage
- [ ] a11y : focus, `aria-label` sur icônes seules, contraste

---

## Design system

Source de vérité visuelle : `frontend/src/app.css`.

- Étendre les tokens ; pas de palette locale
- Accent = action primaire uniquement
- Card seulement si conteneur d’interaction
- Modale : taille selon contenu + scroll interne

Fiches : `docs/fiches/08-studio-frontend.md` (+ FT du domaine).  
Archive = leçons via skill `archive-mine`, jamais code à reporter.

---

## Sortie attendue

UI évidente sans mode d’emploi, agréable, alignée heuristiques + touche
BorderFlow. Si écart volontaire → le dire en une ligne.

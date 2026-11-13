# Analyse UX approfondie — Intégrateur de données

> Version 1.0 — 5 juillet 2026. Document de travail : diagnostic, cible, plan.
> Références comparées : n8n (éditeur de flux), Linear (navigation par intention),
> VS Code (onglets/palette), Airflow (supervision), Retool (inspecteurs).

## 1. Le diagnostic fondamental

**L'application actuelle est organisée par *ressource* (une page par table de la
base) alors qu'un utilisateur travaille par *intention*.** La sidebar expose
7 entrées à plat — Dashboard, Projets, Exécutions, Statistiques, Connexions,
Plugins, Paramètres — qui mélangent trois métiers différents :

| Intention | Qui | Fréquence | Pages concernées |
|-----------|-----|-----------|------------------|
| **Construire** un pipeline | Data engineer | Quotidienne, sessions longues | Projets, Éditeur |
| **Superviser** l'exploitation | Ops / on-call | Quotidienne, sessions courtes | Dashboard, Exécutions, Stats |
| **Administrer** le workspace | Admin | Rare, ponctuelle | Connexions, Plugins, Paramètres, Membres, Audit |

Conséquences concrètes :
- Pendant qu'on construit, 5 entrées de navigation sur 7 sont du bruit (constat exact de l'utilisateur).
- L'éditeur — le cœur du produit — est *une page parmi d'autres*, coincée dans le
  gabarit générique (sidebar + header + padding), alors qu'il mérite tout l'écran.
- La supervision n'a pas de « poste de pilotage » : le dashboard actuel est un
  écran de santé technique, pas un état de l'exploitation.

## 2. Autopsie écran par écran

### 2.1 L'éditeur (le plus critique)

**Structure de page.** Tout est empilé verticalement : barre d'outils, canvas,
puis grille triggers/exécutions/console. Le canvas — l'espace de travail
principal — est réduit à ~26rem de haut et se partage l'écran avec des
préoccupations secondaires. Un pipeline de 10 nœuds oblige à zoomer/dézoomer en
permanence.

**Navigation entre templates.** Aucune. Ouvrir un autre template = perdre son
contexte (scroll, zoom, sélection, console). Pas d'onglets, pas de « récemment
ouverts », pas de retour rapide. C'est LE manque n°1 pour des sessions de
travail réelles.

**Protection du travail.** Le flag `dirty` existe mais **rien n'empêche de
naviguer ailleurs et de perdre ses modifications**. Pas d'autosave, pas de
brouillon : chaque sauvegarde crée une version immuable, ce qui pousse soit à
sur-versionner (pollution de l'historique), soit à ne pas sauvegarder (risque).
Le modèle cible est **brouillon autosauvegardé + « Publier » explicite** qui
crée la version.

**Canvas.**
- Rendu par défaut du preset Rete « classic » : nœuds gris génériques. La couleur
  d'accent par catégorie calculée dans `PipelineNode.accent` n'est **jamais
  affichée** (le preset par défaut l'ignore). Aucune icône, aucun résumé de
  config sur le nœud (un `transform/filter` n'affiche pas sa condition).
- Ajout de nœud par **clic** (position auto au centre) au lieu du
  **glisser-déposer** depuis la bibliothèque vers l'endroit voulu.
- **Pas d'undo/redo.** Une suppression de nœud est irréversible (hors rechargement).
- Pas de raccourcis : Suppr (supprimer), Ctrl+S (sauver), Ctrl+Enter (exécuter),
  Ctrl+D (dupliquer un nœud), espace+drag (pan)…
- Pas de minimap (prévue par la spec §20.4) ni de bouton « recentrer ».
- Les liaisons invalides ne sont pas empêchées (aucune validation de types de
  ports — tout socket accepte tout).

**Panel de propriétés.** Les champs complexes (`rows`, `operations`,
`aggregations`, `cases`, `selectors`) sont des **textareas JSON bruts** : la
moindre virgule casse. Il faut des éditeurs structurés (constructeur de liste
clé/valeur, lignes ajoutables) et un vrai éditeur de code (CodeMirror, T-090)
pour les champs `code`/`condition` avec coloration et validation immédiate.

**Boucle d'exécution.** La console est un petit `<pre>` de 10rem en bas de
grille ; la surbrillance des nœuds (drop-shadow) est le seul retour visuel. Il
manque : le **data preview par nœud** (T-094 — cliquer un nœud exécuté pour voir
ses données en tableau), un compteur lignes/durée directement **sur** chaque
nœud après exécution, et une console dockable/pliable de vraie taille.

### 2.2 Navigation et contexte

- Sélecteurs org/workspace : deux `<select>` natifs dans le header — fonctionnel
  mais « formulaire d'admin ». Un seul menu contextuel (avatar d'orga → workspaces)
  libérerait le header.
- Pas de breadcrumb Projet → Template dans l'éditeur (juste un lien retour).
- Pas de recherche globale ni de palette de commandes (Ctrl+K) — standard 2026
  pour naviguer entre templates/projets sans lâcher le clavier.
- Le bouton de langue est perdu en bas de sidebar ; le profil utilisateur n'a
  pas de page (sessions actives inaccessibles depuis l'UI !).

### 2.3 Supervision

- **Dashboard** : affiche la santé API/moteur — utile à l'admin, pas à l'ops.
  Il devrait répondre à « quoi de cassé ? quoi en cours ? quoi de prévu ? » :
  échecs des dernières 24 h (avec bouton reprise), exécutions en cours (live),
  prochaines échéances cron, volumétrie du jour.
- **Exécutions** : pas d'auto-refresh (une page de supervision figée) ; le détail
  d'une exécution oblige à naviguer vers le template (perte de contexte) — il
  faut un **drawer de détail** (logs, métriques, timeline des nœuds) ouvert sur place.
- Les toasts d'erreur d'exécution n'existent pas (seule la cloche le signale).

### 2.4 Administration

- Correcte dans l'ensemble (c'est le style « admin » qui convient ici).
- Manques : gestion des **membres** du workspace absente de l'UI (API prête !),
  page **audit** absente de l'UI (API prête), page **profil/sessions** absente.

### 2.5 Transversal

- **Vide initial** : bonnes empty-states sur projets/templates, mais pas de
  parcours guidé « premier pipeline » (l'exemple pré-chargé dans l'éditeur est
  un bon début).
- **Accessibilité** : focus clavier non stylé sur les éléments custom (toggle
  switch, nœuds canvas), dropdown cloche sans gestion Échap/clic-extérieur,
  contrastes OK.
- **Thème sombre** (T-109) : à faire d'un bloc — pertinent pour un outil de dev
  utilisé des heures.
- **Densité** : beaucoup de `text-xs` ; acceptable pour un outil pro, à unifier
  avec une échelle typographique cohérente.

## 3. Architecture cible : trois espaces par intention

```
┌────────────────────────────────────────────────────────────────┐
│ [◆] Studio ▾   projet: Démo ▾   [onglets: Tpl A ×] [Tpl B ×] [+]│  ← Studio
│ ┌────────┐ ┌──────────────────────────────────┐ ┌────────────┐ │
│ │Bibliot.│ │        CANVAS (plein écran)       │ │ Inspecteur │ │
│ │(dock)  │ │                                   │ │ (nœud/pipe)│ │
│ └────────┘ └──────────────────────────────────┘ └────────────┘ │
│ ▸ Console / Exécutions / Problèmes        (drawer bas pliable) │
└────────────────────────────────────────────────────────────────┘
```

1. **Studio** (`/studio`) — l'atelier. Gabarit dédié SANS la sidebar générale :
   - barre supérieure fine : logo, sélecteur de projet, **onglets des templates
     ouverts** (persistés par workspace, fermables, réordonnables), actions
     (Publier, Exécuter, ⋯)
   - bibliothèque de nœuds **dockable/pliable** à gauche, **drag & drop** vers le canvas
   - inspecteur à droite : contexte nœud sélectionné OU pipeline (variables,
     triggers, notifications regroupés ici — plus de grille sous le canvas)
   - **drawer bas** pliable : console temps réel, historique, data preview
   - brouillon **autosauvegardé** + bouton **Publier** (= version immuable)
   - raccourcis + palette Ctrl+K + undo/redo
2. **Supervision** (`/ops`) — le poste de pilotage : dashboard opérationnel,
   exécutions auto-rafraîchies avec drawer de détail, statistiques.
3. **Administration** (`/admin`) — connexions, plugins, paramètres, membres,
   audit, profil.

Un **commutateur d'espace** minimal (3 icônes, rail gauche ultra-fin ou menu ◆)
remplace la sidebar à 7 entrées. Chaque espace garde son état quand on change.

## 4. Plan d'exécution priorisé (impact × effort)

### Phase 1 — La charpente (le plus grand gain structurel)
1. Routage en 3 espaces + commutateur ; redirections depuis les anciennes URL.
2. **Studio shell** : gabarit plein écran, onglets de templates ouverts
   (store persisté), garde « modifications non sauvegardées ».
3. Inspecteur unifié à droite (nœud / pipeline avec variables+triggers+notifs),
   drawer bas pour console+historique.
4. Brouillon autosave (localStorage par template) + bouton Publier.

### Phase 2 — Le canvas digne de la spec
5. **Nœuds custom** (composants Svelte via `customize` du plugin Rete) :
   bandeau coloré par catégorie, icône, nom + résumé de config, badges
   d'exécution (✓ 132 lignes · 12 ms) directement sur le nœud.
6. **Drag & drop** bibliothèque → canvas (position du drop).
7. Raccourcis (Suppr, Ctrl+S, Ctrl+Enter, Ctrl+D), fit-view, minimap.
8. **Undo/redo** (historique des snapshots serialize()).

### Phase 3 — La boucle de feedback
9. Data preview par nœud (T-094 : le moteur émet déjà l'événement proto).
10. Console riche : filtres par niveau/nœud, clic sur une ligne → sélectionne le nœud.
11. Dashboard opérationnel + drawer de détail d'exécution + auto-refresh.

### Phase 4 — Le confort
12. Éditeurs structurés dans l'inspecteur (listes clé/valeur, builders) +
    CodeMirror (T-090).
13. Palette de commandes Ctrl+K (navigation + actions).
14. Pages manquantes : membres, audit, profil/sessions.
15. Thème sombre complet (T-109), focus/accessibilité, i18n dans le menu profil.

## 5. Méthode et limite honnête

Je conçois et implémente à partir des heuristiques (Nielsen, lois de Fitts/
Hick), des patterns éprouvés des outils cités, et de la connaissance intime du
code — mais **je ne vois pas l'écran rendu**. Vos yeux restent la boucle de
validation : chaque phase se conclut par un passage navigateur de votre part,
et vos retours re-priorisent la suite. C'est le contrat de travail proposé.

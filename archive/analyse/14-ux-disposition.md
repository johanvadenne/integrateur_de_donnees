# Analyse UX — disposition & mise en page

> Le produit est visuellement propre, mais la **disposition des éléments** paraît
> maladroite. Ce document explique **pourquoi** (les causes structurelles), puis
> **comment y remédier** par un système, surface par surface. Analyse fondée sur la
> lecture directe du code (classes Tailwind citées). Complète l'ergonomie fonctionnelle
> des docs [02](02-fonctionnalite-ux.md) et [06](06-fonctionnalites-evolution.md).

## Diagnostic en une phrase

Ce n'est pas « mal dessiné » — c'est **non systématisé**. Il n'y a ni échelle
d'espacement, ni largeur de contenu, ni langage d'état actif communs : **chaque écran
ré-invente ses valeurs**. L'œil perçoit ces micro-incohérences comme du « maladroit ».
Corriger 3 causes racines réglera 80 % du ressenti.

---

## Les 3 causes racines (transverses)

### C1 — Aucun système d'espacement ni de largeur
Les valeurs Tailwind sont choisies **au coup par coup** :
- headers de section : Studio `px-3 gap-2` ([studio/+layout:58](../integrateur-frontend/src/routes/studio/+layout.svelte#L58)) vs Ops/Admin `px-4 gap-3` ([ops/+layout:45](../integrateur-frontend/src/routes/ops/+layout.svelte#L45)) → le rythme horizontal **change selon l'espace**.
- paddings mélangés `p-4` / `p-6` / `px-4 py-2` / `px-3 py-1.5` / `px-2 py-1` sans logique documentée.
- **largeur de contenu** non uniforme : la vue d'ensemble Ops se cadre en `mx-auto max-w-5xl` ([ops/+page:68](../integrateur-frontend/src/routes/ops/+page.svelte#L68)), mais le `main` de layout est un simple `p-6 overflow-auto` — chaque page décide seule de se capper ou non. Résultat : certaines vues sont centrées et lisibles, d'autres s'étalent bord à bord.
- `app.css` ne définit **aucun** token custom d'espacement/rayon/ombre ; seuls `--text-xs/sm` sont ajustés ([app.css:10](../integrateur-frontend/src/app.css#L10)).

### C2 — Langage d'« état actif » éclaté (le plus visible)
La même notion « sélectionné » a **quatre** traitements différents :
| Où | Actif | Fichier |
|---|---|---|
| Rail (espaces) | `bg-indigo-600 text-white` (plein) | [SpaceRail:58](../integrateur-frontend/src/lib/components/SpaceRail.svelte#L58) |
| Nav Ops/Admin | `bg-neutral-100 font-medium` (gris) | [ops/+layout:52](../integrateur-frontend/src/routes/ops/+layout.svelte#L52) |
| Onglets Studio | `bg-neutral-50 font-medium` (gris **plus clair**) | [studio/+layout:69](../integrateur-frontend/src/routes/studio/+layout.svelte#L69) |
| Puce onglets | `bg-indigo-50 text-indigo-700` | [ContextSelects:89](../integrateur-frontend/src/lib/components/ContextSelects.svelte#L89) |

L'accent (indigo) apparaît au rail et sur une puce, mais les navigations de section
l'ignorent au profit de gris **différents entre eux**. L'utilisateur ne « lit » pas un
système cohérent de sélection → sensation de patchwork.

### C3 — Le shell est dupliqué 3 fois
`studio/+layout`, `ops/+layout` et `admin/+layout` ré-implémentent **le même**
`flex h-screen overflow-hidden bg-neutral-50` + `<SpaceRail>` + `<header>` + `<main>` +
`<Toasts>` + la teinte workspace. Trois copies = **dérive garantie** (c'est exactement
l'origine de C1/C2 : les valeurs divergent d'une copie à l'autre). Aucun composant
`AppShell` ne factorise le cadre.

---

## Problèmes par surface

### Ossature & navigation
- **Header Studio : lignes de base mélangées.** Les `<select>` de contexte sont `items-center py-2` tandis que les onglets sont `items-end` (`rounded-t-lg`) dans un header `items-stretch` ([studio/+layout:58-64](../integrateur-frontend/src/routes/studio/+layout.svelte#L58)). Contexte et onglets **ne partagent pas de ligne de base** → léger décalage visuel permanent.
- **Rail : formes hétérogènes.** Icônes d'espace `rounded-xl`, avatar `rounded-full`, marque = glyphe brut `◆ text-3xl` ([SpaceRail:51](../integrateur-frontend/src/lib/components/SpaceRail.svelte#L51)). Trois vocabulaires de forme sur 56 px de large.
- **Pas de largeur de lecture au niveau du cadre** (cf. C1) → sur grand écran, les vues non cappées ont des lignes trop longues.

### Éditeur (le cœur — là où « maladroit » se ressent le plus)
- **Barre d'outils mono-rangée surchargée** ([+page:949](../integrateur-frontend/src/routes/studio/t/[id]/+page.svelte#L949)) : titre + toggle visual/json + import + export + champ recherche `w-48` + **6 boutons** (API, Partager, Enregistrer, Points d'arrêt, Debug, Exécuter) + undo/redo — le tout en `text-xs`, `py-0.5`/`py-1`. Trop de cibles minuscules sur une seule ligne, sans regroupement lisible (primaire vs secondaire vs rare).
- **Inspecteur à largeur fixe `w-72` non redimensionnable** ([+page:1193](../integrateur-frontend/src/routes/studio/t/[id]/+page.svelte#L1193)) : (a) il **étrangle le canvas** (le canvas est `flex-1` mais amputé de 288 px + un sliver `w-6`), (b) `w-72` est **trop étroit** pour les formulaires de connecteur (mapping de colonnes, JSON) qui y vivent. Rien n'est redimensionnable dans tout l'éditeur (largeurs `w-72`, `w-48`, `w-6`, `max-w-72` figées).
- **Double domicile pour la config d'un nœud** : elle apparaît à la fois dans l'**inspecteur de droite** ([:1193](../integrateur-frontend/src/routes/studio/t/[id]/+page.svelte#L1193)) **et** dans l'onglet « config » du **tiroir du bas** ([:1278](../integrateur-frontend/src/routes/studio/t/[id]/+page.svelte#L1278)). Deux endroits pour la même tâche → « où est-ce que je configure ? ».
- **Tiroir bas à hauteur variable selon l'onglet** (config/console/data/history ont des hauteurs différentes) → le contenu « saute » quand on change d'onglet.
- **Bon point** : l'accent est ici bien utilisé — seul le bouton **Exécuter** est plein indigo ([:1065](../integrateur-frontend/src/routes/studio/t/[id]/+page.svelte#L1065)), le reste est neutre. Le problème est la **densité**, pas l'accent.

### Écrans denses (supervision / admin)
_(échantillon lu : vue d'ensemble Ops — le motif se généralise.)_
- **Grilles non responsives** : les tuiles d'état sont `grid grid-cols-3 gap-4` **sans** variantes (`sm:`/`lg:`) ([ops/+page:70](../integrateur-frontend/src/routes/ops/+page.svelte#L70)) → 3 colonnes forcées même en fenêtre étroite (Tauri redimensionné, split-screen) = tuiles comprimées.
- **Séparateurs quasi invisibles** : `divide-neutral-50` / `divide-y divide-neutral-50` ([:100](../integrateur-frontend/src/routes/ops/+page.svelte#L100)) — sur fond `neutral-50`, les lignes de séparation **disparaissent** ; les listes semblent des blocs indistincts.
- **Rythme vertical au jugé** : `space-y-4`, cartes `p-4`, en-têtes de panneau `px-4 py-2 text-xs uppercase`, rangées `px-4 py-2` — cohérent *dans cette page*, mais ces valeurs sont réécrites à la main partout (pas de primitive partagée → risque de divergence page à page).

### Modales & formulaires
- **Une seule taille `max-w-md` pour TOUTES les modales** ([Modal:52](../integrateur-frontend/src/lib/components/Modal.svelte#L52)) (~448 px). Or `ConnectionFormModal` y met **deux zones JSON** (config + credentials) : ~448 px est **trop étroit** pour éditer du JSON confortablement. Pas de variantes de taille.
- **Pas de `max-height` ni de scroll interne** : le corps est un simple `p-4` ([Modal:70](../integrateur-frontend/src/lib/components/Modal.svelte#L70)) sous un `pt-[15vh]` fixe → une modale haute (connexion + test) peut **déborder** du viewport sans zone défilante dédiée.

---

## Comment améliorer — mettre en place un système

L'objectif n'est pas de redessiner, mais de **remplacer les valeurs ad hoc par des
décisions prises une seule fois**. Par ordre de fondation :

### 1. Un composant `AppShell` unique (supprime C3, et donc C1/C2 par construction)
Factoriser `rail + header + main` dans un seul composant paramétré par section :
```
<AppShell {navItems} active={…}>
  {#snippet content()} … {/snippet}
</AppShell>
```
Bénéfice immédiat : **un seul** rythme de header, **un seul** style d'onglet actif, **une
seule** largeur de contenu — les trois `+layout` n'ont plus qu'à passer leurs `navItems`.

### 2. Des tokens sémantiques (dans `app.css`, `@theme`)
Définir une fois, réutiliser partout :
- **Espacement** : conventionner 3-4 pas (`gutter` = padding de page, `gap` = entre éléments, `stack` = vertical entre sections) et s'y tenir — p. ex. page `p-6`, sections `space-y-6`, cartes `p-4`, rangées `px-4 py-2.5`. Interdire les `px-3`/`gap-2` isolés.
- **Accent** : `--accent` (indigo). **État actif unifié** : rail = plein (`bg-accent text-white`), nav secondaire = doux (`bg-accent-50 text-accent-700`) — le même partout (fin des gris divergents neutral-50/100).
- **Bordures/surfaces** : `--border` visible (`neutral-200`), et **jamais** `divide-neutral-50` pour des séparateurs (passer à `divide-neutral-200/100`).

### 3. Une largeur de lecture au niveau du shell
Le `<main>` non-pleine-page (Ops/Admin) applique lui-même `mx-auto w-full max-w-6xl`
(l'éditeur reste plein écran). Plus aucune page n'a à s'en soucier.

### 4. Panneaux redimensionnables + inspecteur plus large
- Rendre l'inspecteur et le tiroir **redimensionnables** (poignée de drag, largeur mémorisée) ; largeur par défaut **≥ `w-80`/`w-96`** pour les formulaires de connecteur.
- Choisir **un seul** domicile pour la config d'un nœud (recommandé : l'inspecteur latéral) et retirer le doublon du tiroir « config » → le tiroir se concentre sur console/données/historique.
- Fixer une **hauteur de tiroir stable** (mémorisée), pour que le contenu ne saute plus entre onglets.

### 5. Dégraisser la barre d'outils de l'éditeur
La réorganiser en **3 clusters** : gauche = identité + bascule visual/JSON ; centre = flexible ; droite = actions. **Déplacer les actions secondaires/rares** (import, export, points d'arrêt) dans un menu « ⋯ » ; ne garder visibles que **Exécuter** (primaire), Enregistrer, Debug, Partager/API. Réduit de ~10 contrôles à ~5 sur la ligne.

### 6. Modales à variantes de taille
`size?: 'sm' | 'md' | 'lg' | 'xl'` → `max-w-sm/md/2xl/4xl` ; **`lg`/`xl`** pour
`ConnectionFormModal` (JSON) ; ajouter `max-h-[80vh]` + `overflow-y-auto` au corps.

### 7. Grilles et densité responsives
- Tuiles/cartes : `grid-cols-1 sm:grid-cols-2 lg:grid-cols-3` (jamais `grid-cols-3` nu).
- Densité de tableau conventionnée (hauteur de rangée, en-tête `sticky`, alignement des colonnes numériques à droite) via une classe/table partagée.

---

## Priorisation (impact ressenti / effort)

| Rang | Chantier | Effet | Effort |
|---|---|---|---|
| 1 | **Tokens sémantiques** (espacement, accent, état actif, bordures) | Élevé — supprime C1/C2 partout | Faible |
| 2 | **`AppShell` unifié** (+ largeur de lecture) | Élevé — supprime C3 | Moyen |
| 3 | **Barre d'outils éditeur en clusters + menu ⋯** | Élevé (cœur du produit) | Moyen |
| 4 | **Inspecteur redimensionnable ≥ w-80 + config à un seul endroit** | Élevé (cœur) | Moyen |
| 5 | **Modales à variantes + scroll interne** | Moyen | Faible |
| 6 | **Grilles responsives + séparateurs visibles + densité tableau** | Moyen | Faible |

**Lecture rapide** : les rangs 1-2 sont la **fondation** (un jour ou deux de travail
ciblé) et règlent l'essentiel du « maladroit » ressenti sur *tous* les écrans à la fois,
parce qu'ils remplacent des dizaines de valeurs isolées par quelques décisions centrales.
Les rangs 3-4 concentrent l'effort là où l'utilisateur passe son temps (l'éditeur).

> Note : ces changements sont **de la disposition/CSS**, sans toucher à la logique — donc
> peu risqués et parfaitement compatibles avec la mise en place du socle de tests
> ([13-plan-tests-frontend.md](13-plan-tests-frontend.md), section composants/a11y).

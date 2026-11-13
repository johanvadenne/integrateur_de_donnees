# FT-11 — Édition & complétion des modules (studio)

- Statut: done
- Owner: Frontend + Engine (+ Backend pour run / preview)
- Liens archive: FT-06 ; spec §10–13 ; retour_test_01/04/05/06 ; analyse/06 ; ux skill
- Complète : [06-nodes-connectors.md](06-nodes-connectors.md), [08-studio-frontend.md](08-studio-frontend.md)

## Objectif

Donner au développeur un **contrat opérationnel** pour terminer les modules déjà
présentés dans le studio (`filter`, `join`, `transform`, `script`, `switch`, …)
et en ajouter de nouveaux **sans inventer une UI ou un JSON ad hoc**.

Inspiration UX (comportement, pas copie visuelle) :

| Référence | Ce qu’on reprend |
|-----------|------------------|
| **Informatica** | Ports explicites ; schéma amont visible ; **mapping colonnes** drag/drop ; typage des champs ; lecture ≠ écriture |
| **n8n** | Panneau de paramètres par nœud ; **picker de champs** dans les expressions ; une maison pour configurer ; test / aperçu proche du nœud |

Touche BorderFlow (skill UX) : zéro prose d’aide ; boutons / onglets autosuffisants ;
canvas dominant ; popup redimensionnable.

## Périmètre / Non-objectifs

**In**

- Catalogue modules (`frontend/src/lib/editor/catalog.ts`) + icônes + ports
- Shell d’édition unique (popup flottante) + onglets par famille
- Schéma `config` JSON **par type** (contrat stable graphe ↔ runner)
- Propagation schéma amont (`fields`) pour Entrants / expressions / mapping
- Design issues (`design-issues.ts`) alignés sur les configs
- Dispatch exécution par `node.type` (API runner v0 → engine FT-05)
- Mini-langage d’expressions partagé (filtre, transforme, conditions)
- Modules manquants MVP listés ci-dessous (agrégat, tri, dédup, if/else…)

**Out**

- Marketplace plugins ; un item bibliothèque par connecteur SaaS
- Collab multi-curseur ; diff visuel de versions
- Copier le code `archive/integrateur-frontend` tel quel
- Remplacer Rete dans cette fiche (décision FT-08)

## État actuel (baseline à compléter)

Fichiers pivots :

| Fichier | Rôle |
|---------|------|
| `frontend/src/lib/editor/catalog.ts` | Types, ports, labels |
| `frontend/src/lib/editor/rete.ts` | Canvas, serialize `nodes` / `edges` |
| `frontend/src/lib/editor/design-issues.ts` | Validation conception |
| `frontend/src/routes/flows/[id]/+page.svelte` | Shell studio + dirty nav + flash câblage |
| `frontend/src/lib/editor/config/ProcessPanel.svelte` | Onglets process Entrants · Config · Test |
| `api/src/runner.rs` | DAG process + `test_node` (aperçu / schema_drift) |

Maturité :

| Module | Canvas | Config UI | Persist config | Runner | Test nœud |
|--------|--------|-----------|----------------|--------|-----------|
| `source` | OK | Connexion · Champs · Test | OK | OK | OK (read) |
| `target` | OK | Connexion · Colonnes · Assignation · Test | OK | OK | OK (dry) |
| `filter` | OK | Entrants · Filtre · Test | OK | OK | OK |
| `switch` | OK | Entrants · Branches · Test | OK | OK | OK |
| `transform` | OK | Entrants · Variables · Test | OK | OK | OK |
| `join` | OK | Entrants · Clés · Test | OK | OK | OK |
| `script` | OK | Entrants · Code · Test | OK | Non (FT-05) | Non |
| `aggregate` | OK | Entrants · Métriques · Test | OK | OK | OK |
| `sort` | OK | Entrants · Tri · Test | OK | OK | OK |
| `deduplicate` | OK | Entrants · Clés · Test | OK | OK | OK |
| `if_else` | OK | Entrants · Branches · Test | OK | OK | OK |

Contrat shell / studio aussi couvert : `ModuleDef.tabs` + `schemaOut` ; refus câblage + flash court ; confirm dirty (`beforeNavigate` / `beforeunload`) ; `POST /api/flows/:id/nodes/:nodeId/test`.

Hors FT-11 (suivants) :

1. Script sandbox WASM/JS — [FT-21](21-script-runtime.md) (+ FT-05 / FT-09).
2. Filtre multi-langage + éditeur — [FT-19](19-filtre-langages-editeur.md).
3. Incoming au run + préfixe join — [FT-20](20-incoming-join-prefix.md).
4. Formats I/O selon connecteur — [FT-22](22-io-formats-connecteur.md).
5. Module unique **Connexion** (FT-06).
6. Contrôle avancé P2 : wait / retry / foreach / subflow.
7. Suite de tests d’intégration automatisés (cargo/CI) — non bloquant pour le contrat runtime.
   UX édition modules livrée : [FT-18](18-studio-module-ux-pass.md).

## Concepts & modèle de données

### Nœud dans le graphe

```json
{
  "id": "uuid",
  "type": "filter",
  "label": "Filtre commandes",
  "x": 120,
  "y": 80,
  "config": { }
}
```

`type` ∈ catalogue. `config` = objet typé ci-dessous. Ne pas stocker de secrets
dans `config` — seulement `connection_id`.

### Manifest catalogue (étendre `ModuleDef`)

Chaque module déclare au minimum :

- `type`, `label`, `accent`, `inputs[]`, `outputs[]`, `height?`
- Famille : `io` | `transform` | `control` | `script`
- Onglets de config attendus (voir shell)
- Schéma de sortie : `passthrough` | `extend` | `replace` | `branch`

### Contrats `config` par type (v0)

#### `source` (lecture)

```json
{
  "label": "string",
  "operation": "read",
  "connection_id": "uuid",
  "path": "string",
  "format": "csv|json|jsonl|raw",
  "separators": ["comma", "..."],
  "fields": [{ "name": "string", "type": "string|number|boolean|date|json" }]
}
```

#### `target` (écriture)

Comme `source` avec `operation: "write"` + :

```json
{
  "mappings": [{ "source": "champ_amont", "target": "champ_cible" }]
}
```

Règles mapping (Informatica-like) :

- Une **cible** ← au plus une source
- Une **source** peut alimenter N cibles
- Auto-map Exact / Approx. + Effacer (déjà en place)

#### `filter`

```json
{
  "label": "string",
  "expression": "quantite > 0 && statut == \"OK\""
}
```

- Entrée / sortie : même schéma (passthrough)
- Lignes pour lesquelles l’expression est vraie passent ; sinon drop
- Expression : mini-langage (pas de JS arbitraire)

#### `switch`

```json
{
  "label": "string",
  "field": "statut",
  "cases": [{ "value": "A" }, { "value": "B" }]
}
```

- Ports de sortie : un par case (ordre = index) + `default`
- V0 : égalité stricte sur `field` ; expressions avancées = slice suivante
- UI doit **synchroniser** le nombre de ports canvas avec `cases.length`

#### `transform`

```json
{
  "label": "string",
  "variables": [{ "name": "total_ttc", "expression": "prix * 1.2" }],
  "fields": [{ "name": "string", "type": "string" }]
}
```

- `fields` = schéma sortant (amont + variables nommées)
- Mode v0 : **étendre** la ligne (pas de drop de colonnes sauf slice dédiée)
- Plus tard : ops explicites `rename` / `drop` / `cast` (style Informatica Expression)

#### `join`

```json
{
  "label": "string",
  "join_type": "inner|left|right|full|union",
  "left_key": "id",
  "right_key": "id",
  "prefix_right": false
}
```

- Ports : `left`, `right` → `output`
- Schéma sortant = union des champs ; collision → préfixe `right_` si `prefix_right`

#### `script`

```json
{
  "label": "string",
  "language": "javascript",
  "source": "// input: rows[] ; return rows[]\n"
}
```

- Sandbox uniquement (FT-05 / FT-09) — jamais `eval` dans l’API
- Contrat runtime : `input` (batch) → `output` (batch) ; documenter dans l’UI par placeholder, pas un paragraphe d’aide

### Modules à ajouter (catalogue + config)

Ordre recommandé :

| Priorité | `type` | Ports | Config clé |
|----------|--------|-------|------------|
| P0 | Finir `join`, `script`, run process | — | ci-dessus |
| P1 | `aggregate` | in → out | `group_by[]`, `metrics[{fn, field, as}]` |
| P1 | `sort` | in → out | `keys[{field, dir}]` |
| P1 | `deduplicate` | in → out | `keys[]`, `keep: first\|last` |
| P1 | `if_else` | in → `true`/`false` | `expression` |
| P2 | `wait` | in → out | `duration_ms` ou expression |
| P2 | `retry` | wrap / in→out | `max`, `delay_ms`, `backoff` |
| P2 | `foreach` | in → out | `items_field` ou expression |
| P2 | `subflow` | in → out | `flow_id`, mapping params |
| P3 | Fusion `source`+`target` → `connection` | selon mode | onglets FT-06 |

Ne **pas** ajouter un module par connecteur ; étendre le nœud I/O / Connexion.

### Shell d’édition (contrat UI)

**Disposition** : voir [FT-12](12-module-editor-shell.md) — deux bandeaux bas
(Édition + Aperçu/Test) + mode grande popup redimensionnable. Rail droit =
flux uniquement (pas la config nœud).

| Famille | Onglets bandeau Édition |
|---------|---------------------------|
| Source | Connexion · Champs |
| Cible | Connexion · Colonnes · Assignation |
| Connexion (cible FT-06) | Connexion · Lecture/Écriture · Mapping · Paramètres |
| Transform / filtre / agrégat / tri / dédup | Entrants · Config |
| Switch / if_else | Entrants · Branches |
| Join | Entrants · Clés |
| Script | Entrants · Code |

Règles :

- Onglet **Entrants** = schéma amont + nom du module (reconnaissance > rappel)
- **Assignation / Mapping** = board deux colonnes + drag (cible déjà exemplaire)
- Expressions : chips cliquables des champs amont (n8n-like) ; pas de JSON brut pour le cas courant
- **Tester** alimente le bandeau Aperçu (FT-12), pas un onglet caché dans Édition
- Panneaux config factorisés (`lib/editor/config/…`) ; shell = FT-12

### Mini-langage d’expressions

Partagé par `filter`, `transform.variables`, `if_else` (et plus tard wait dynamique).

**v0 minimum**

- Accès champ : `nom` ou `row.nom`
- Comparaisons : `== != > >= < <=`
- Logique : `&& || !`
- Littéraux : nombre, `"chaine"`, `true`/`false`/`null`
- Arithmétique : `+ - * / %`
- Fonctions : `upper lower trim len coalesce round`

**Interdits** : accès FS/réseau, appels JS, recursion non bornée (plafond profondeur / longueur — leçon archive S20).

Parser **une fois** en AST côté moteur ; le front peut faire une validation syntaxique légère.

### Propagation de schéma

`collectIncomingFields(nodeId)` (déjà ébauché) doit devenir la source unique :

1. Remonter les arêtes entrantes
2. Union ordonnée des `config.fields` des producteurs
3. `transform` / `aggregate` publient leur propre `fields`
4. Dérive au Test : signaler ajout/suppression de colonnes — **pas** de merge silencieux (vision)

### Câblage (ports)

| Règle | Comportement |
|-------|--------------|
| Source / lecture pure | pas d’entrée |
| Cible / écriture pure | pas de sortie |
| Join | `left` et `right` obligatoires |
| Switch / if_else | une arête max par port de sortie v0 |
| Type incompatible | toast court + refus de lien |

Étendre `design-issues.ts` pour chaque nouveau type (clés join vides, expression vide, script vide, etc.).

## Contrats (API REST / gRPC / events UI)

### Graphe

- Persistance : `PUT /api/flows/:id` body `{ graph: { nodes, edges } }` (FT-04)
- Validation conception : client d’abord ; API peut rejeter run si erreurs bloquantes

### Preview / test module

Déjà amorcé pour I/O fichiers. Généraliser :

```
POST /api/flows/:id/nodes/:nodeId/test
Body: { use_sample?: bool, limit?: number }
→ { ok, preview: { fields, rows }, schema_drift?, message }
```

Pour un nœud process : exécuter le **sous-chemin** amont jusqu’à ce nœud (slice engine).

### Run flux

```
POST /api/flows/:id/run
```

Runner (puis engine) :

1. Ordre topologique
2. Dispatch `match node.type`
3. Batch tabulaire entre nœuds
4. Events / steps pour le panneau Logs studio (FT-07)

v0 API synchrone acceptable tant que le graphe reste petit ; bascule gRPC FT-05 sans changer le `config` JSON.

## Règles métier & sécurité

- Secrets uniquement via `connection_id` + coffre FT-03
- Expressions sandboxées ; scripts WASM/JS runtime isolé (FT-05/09)
- Identifiants SQL (quand SQL arrivera) quotés — pas de concat dans l’UI
- Pas d’exécution de code à l’import JSON du graphe
- Confirm avant perte de config dirty (navigation)

## Plan de slices (ordre de code)

1. ~~**Corriger persist + UI** `join` et `script`~~
2. ~~**Runner process** : `filter` → `transform` → `target`~~
3. ~~**Join** exécutable + validation ports~~
4. ~~**Switch** + ports dynamiques~~
5. ~~**aggregate / sort / deduplicate / if_else`** (catalogue + UI + runner)~~
6. ~~Factoriser panneaux config~~ (`lib/editor/config/ProcessPanel.svelte`)
7. Unifier `connection` → **FT-06**
8. Contrôle avancé (wait, retry, foreach, subflow) → **hors MVP FT-11**

## Critères d’acceptation

- [x] `join` : UI Clés (type + left_key + right_key) persistée et rechargée
- [x] `script` : éditeur code + language persistés ; placeholder contrat input/output
- [x] `filter` / `transform` / `switch` : config complète round-trip save/reload
- [x] Run d’un flux `source → filter → transform → target` produit le fichier attendu
- [x] Run `source_a + source_b → join → target` (deux entrées)
- [x] Design issues bloquent le run si erreurs `error` (pas seulement warning)
- [x] Mapping cible inchangé fonctionnellement (Exact / Approx. / drag)
- [x] Nouveau module P1 (`sort` / `aggregate` / `deduplicate` / `if_else`) via catalogue + panneau + dispatch sans fork du shell
- [x] Aucun secret en clair dans `graph` JSON (`connection_id` seulement)
- [x] UX : onglets ≤ 1–2 mots ; pas de paragraphe d’aide dans la popup
- [x] Onglet **Test** process + `POST .../nodes/:nodeId/test` (preview + `schema_drift`)
- [x] Refus de câblage incompatible + feedback court
- [x] Confirm dirty à la navigation
- [x] Manifest catalogue : `family` + `tabs` + `schemaOut`

## Décisions ouvertes

- Fusion calendrier `source`/`target` → `connection` (garder alias de type pour compat graphes ?)
- Expressions : dialecte maison vs sous-ensemble type CEL — **maison v0** recommandé
- Script : JS seul au MVP ou JS+Python stub (exécution = FT-05)
- Où vit l’évaluateur d’expressions : `api` (transition) vs `engine` (cible)

## Références archive (leçons, pas code à reporter)

**Garder**

- Un nœud connexion configurable (retour_01)
- Mapping écriture visuel + truncate / pre-post SQL plus tard (retour_05/06)
- Schéma amont visible + test dérive (retour_04)
- Expressions riches plutôt que tout pousser au script (analyse/06 §1.1)

**Éviter**

- Bibliothèque explosive 1 connecteur = 1 nœud
- Config JSON brut pour map/transform du quotidien
- Inspecteur fixe qui étrangle le canvas
- `eval` / recursion d’expressions non bornée
- Reporter handlers/composants archive tels quels

**Fichiers**

- `archive/retour_test_01.md` … `06.md`
- `archive/analyse/06-fonctionnalites-evolution.md`
- `archive/analyse/14-ux-disposition.md`
- `archive/spec-integrateur-v2.md` §10–13
- `.cursor/skills/ux-frontend/SKILL.md`

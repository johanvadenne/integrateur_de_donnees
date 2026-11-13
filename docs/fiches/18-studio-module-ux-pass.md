# FT-18 — Passe UX édition de modules (studio)

- Statut: implemented
- Owner: Frontend (+ Backend / Engine pour suites runtime)
- Liens : [FT-11](11-modules-edition.md), [FT-12](12-module-editor-shell.md),
  [FT-17](17-dettes-produit-studio.md), skill `ux-frontend`
- Suites runtime / I/O : [FT-19](19-filtre-langages-editeur.md),
  [FT-20](20-incoming-join-prefix.md), [FT-21](21-script-runtime.md),
  [FT-22](22-io-formats-connecteur.md)

## Objectif

Passer UX du studio d’édition de modules : densifier les formulaires, clarifier
mapping & ports, corriger les panneaux process (filtre, join, transform, script,
agrégat, tri…), session active, clipboard texte, aperçu borné.

Touche BorderFlow : zéro prose ; contrôles autosuffisants ; canvas lisible.

## Périmètre / Non-objectifs

**In (livré)**

- Shell + panneaux `IoPanel` / `ProcessPanel` + canvas + session + clipboard
- Persist graphe des champs UI (`language`, `mode`, `incoming_*`,
  `right_prefix`, …) — runtime honoré via FT-19…22

**Out (fiches dédiées)**

| Sujet | Fiche |
|-------|--------|
| Filtre : vrai éditeur + JS/Python/Rust exécutés | [FT-19](19-filtre-langages-editeur.md) |
| Incoming honoré au run + préfixe join = label module | [FT-20](20-incoming-join-prefix.md) |
| Script exécuté (row/batch, sandbox) | [FT-21](21-script-runtime.md) |
| Formats I/O selon connecteur (csv/json/jsonl/raw) | [FT-22](22-io-formats-connecteur.md) |
| Marketplace ; nœud Connexion unifié | FT-06 |
| Sandbox WASM complète | FT-05 / FT-09 |
| Ops / historique | FT-13 / FT-14 |

## Livré (état code)

### Shell & aperçu

| Règle | État |
|-------|------|
| Largeur champs utile (max ~28–36 rem) | OK |
| Sous-onglets en **colonne verticale à droite** | OK |
| Marge champs ↔ bandeau Aperçu réduite | OK |
| Un seul nom (header shell) | OK |
| Aperçu Brut + Tableau ; limites 10/100/1000 | OK |
| Garde volume tableau (cellules trop nombreuses) | OK |
| Tester → alimente le bandeau aperçu | OK |

### Source / cible

| Règle | État |
|-------|------|
| Chemin masqué sans connecteur | OK |
| Plus de placeholder `chemin/fichier.csv` | OK |
| Séparateurs `raw` lisibles | OK |
| Lire disabled sans connecteur/chemin ; +Champ manuel | OK |
| Assignation : types source + cible ; plus de « Déposer » | OK |
| Formats dynamiques selon connecteur | OK (FT-22) |

### Canvas

| Règle | État |
|-------|------|
| Tailles nœuds homogènes (exceptions multi-ports) | OK |
| Ports centrés verticalement | OK |
| Switch / if_else / join : libellés de ports | OK |

### Process

| Règle | État |
|-------|------|
| Entrants : modes tous / sélection / exclusion (UI + persist) | OK (+ run FT-20) |
| Filtre : sélecteur langue + zone code + DnD champs | OK (+ runtime FT-19) |
| Join : coche préfixe ; champ `right_prefix` | OK (+ défaut label + run FT-20) |
| Transform / tri : édition en ligne | OK |
| Agrégat : onglets Group by / Agrégats | OK |
| Script : 3 langues + mode row/batch (UI) | OK (+ run FT-21) |

### Session & clipboard

| Règle | État |
|-------|------|
| Refresh token tant qu’actif | OK (`startActivityKeepalive`) |
| Ctrl+C/V texte natif dans champs (pas copy module) | OK |

## Concepts & modèle de données (persistés)

Champs `config` introduits ou stabilisés par cette passe :

```json
{
  "incoming_mode": "all|include|exclude",
  "incoming_fields": ["…"],
  "language": "javascript|python|rust",
  "expression": "…",
  "prefix_right": false,
  "right_prefix": "…",
  "mode": "row|batch",
  "source": "…"
}
```

Sémantique runtime complète : FT-19 (filtre), FT-20 (incoming/join), FT-21 (script).

## Contrats

| Sujet | Contrat | Suite |
|-------|---------|--------|
| Preview limit | `POST …/nodes/:id/test` body `limit?: 10\|100\|1000` | OK |
| Session | refresh tant qu’activité (FT-01) | OK |
| Incoming | persist graphe | honoré run (FT-20) |
| Filtre lang | UI + expression/JS/Py/Rust | FT-19 |
| Join prefix | `prefix_right` + `right_prefix` | défaut label (FT-20) |
| Script | UI `language` + `mode` | exécution (FT-21) |
| Formats I/O | catalogue connecteur | FT-22 |

Fichiers pivots livrés :

- `frontend/src/lib/editor/shell/*`
- `frontend/src/lib/editor/config/IoPanel.svelte`, `ProcessPanel.svelte`
- `frontend/src/lib/editor/CanvasNode.svelte`, `rete.ts`
- `frontend/src/routes/flows/[id]/+page.svelte`
- `frontend/src/lib/stores/auth.ts` (keepalive)
- `api/src/expr.rs` (tests filtre), `runner.rs` (join prefix bool)

## Règles métier & sécurité

- Pas d’exécution filtre/script hors sandbox (FT-05/09) — UI ne doit pas mentir
  (suites FT-19/21)
- Preview : jamais de gros fichier sans borne
- Zéro secret dans preview
- UX : pas de paragraphe d’aide ; empty states 1 ligne

## Critères d’acceptation

**UI / shell — done**

- [x] Champs édition ≠ pleine largeur ; marge champs↔aperçu réduite
- [x] Sous-onglets édition en colonne à droite
- [x] Aperçu Brut + Tableau ; 10/100/1000 ; refus rendu si volume dangereux
- [x] Séparateurs lisibles ; chemin absent sans connecteur ; plus de placeholder CSV
- [x] Lire / +Champ cohérents (disabled / title)
- [x] Assignation : types visibles ; pas de « Déposer »
- [x] Ports centrés ; tailles nœuds homogènes (exceptions multi-ports)
- [x] Un seul nom process ; switch (et co) montre les ports
- [x] Entrants UI tous / sélection / exclusion
- [x] Session renouvelée tant qu’actif
- [x] Ctrl+C/V texte sans copier le module
- [x] Transform / tri en ligne ; agrégat onglets
- [x] Sélecteurs filtre/script (langue, mode) visibles

**Suites**

- [x] Filtre éditeur CM6 + langages exécutés → [FT-19](19-filtre-langages-editeur.md)
- [x] Incoming au run + préfixe join = label → [FT-20](20-incoming-join-prefix.md)
- [x] Script sandbox row/batch → [FT-21](21-script-runtime.md)
- [x] Formats selon connecteur → [FT-22](22-io-formats-connecteur.md)

## Décisions

- Passe UX close ; dettes runtime isolées en FT-19…22 (pas de scope creep FT-18)
- Éditeur code : CodeMirror 6 (décision reportée / figée dans FT-19)
- Seuil preview volume : cellules > 50k (implémenté)

## Références

- Retours utilisateur session studio
- FT-12 shell ; FT-11 configs ; FT-17 dettes
- Archive : `analyse/01-securite.md` (sandbox, expr) — leçons, pas code à reporter
- **Dédup** ≠ **Agrégat**

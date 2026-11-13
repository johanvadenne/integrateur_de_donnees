# FT-19 — Filtre : langages réels + éditeur de code

- Statut: ready — **v0 livré** (expression + JS/Python/Rust via engine)
- Owner: Frontend + Engine (+ Backend runner transition)
- Liens : [FT-18](18-studio-module-ux-pass.md), [FT-11](11-modules-edition.md),
  [FT-05](05-engine-runtime.md), [FT-09](09-security-baseline.md),
  [FT-21](21-script-runtime.md), [FT-25](25-rust-user-runtime.md)

## État livré (v0)

| Attendu fiche | Réalité |
|---------------|---------|
| CM6 + DnD champs | `CodeEditor.svelte` (CM6) dans `ProcessPanel` |
| Défaut `expression` | Nouveaux nœuds + dispatch runner |
| `javascript` sandboxé | Engine gRPC → guest Wasmtime/Boa ([FT-05](05-engine-runtime.md)) |
| `python` | Engine guest RustPython ; UI activée |
| `rust` | DSL Wasmtime ([FT-25](25-rust-user-runtime.md)) ; UI activée |
| Coloration CM6 | JS highlight ; expression/python/rust = texte |

**Reste** : assets `.wasm` à builder (`guests/build.sh`) si absents
  (sinon erreur claire côté engine). Campagne filter / `E_EXPR` →
  [FT-16](16-campagne-durcie.md) (**done**).

## Objectif

Aligner le module **Filtre** sur le produit : expression dans un **vrai éditeur
de code**, langage choisi **réellement exécuté** (pas un libellé trompeur),
champs amont glissables, tests automatisés.

## Périmètre / Non-objectifs

**In (v0)**

- Remplacer le `textarea` filtre par **CodeMirror 6**
- Contrats d’exécution : `expression` + `javascript` (+ refus explicite autres)
- DnD / clic champ → insertion au curseur
- Tests unitaires expr + JS
- Message d’erreur clair si langage non supporté / syntaxe invalide

**Out**

- Marketplace de snippets ; debug pas-à-pas
- Module Script (→ [FT-21](21-script-runtime.md), livré séparément)
- Isolation engine renforcée (fuel/mémoire) → [FT-05](05-engine-runtime.md) / [FT-09](09-security-baseline.md)

## Concepts & modèle de données

### Config nœud `filter`

```json
{
  "label": "…",
  "language": "expression" | "javascript" | "python" | "rust",
  "expression": "…",
  "incoming_mode": "all",
  "incoming_fields": []
}
```

Incoming appliqué **avant** l’évaluation (FT-20).

### Langages

| `language` | Comportement v0 |
|------------|-----------------|
| `expression` (défaut **nouveaux** nœuds) | Mini-langage `api/src/expr.rs` |
| `javascript` | Booléen via engine guest JS : `row` → truthy/falsy |
| `python` | Booléen via engine guest RustPython |
| `rust` | DSL Wasmtime ([FT-25](25-rust-user-runtime.md)) |

**Migration** : pas de double eval silencieuse expression↔JS. Défaut UI nouveau
nœud = `expression`.

### Contrat runtime (JS / Python / Rust)

- Entrée : `row` (map champ → string)
- Sortie : truthy → garder ; falsy → drop
- Isolation : engine gRPC Wasmtime ([FT-05](05-engine-runtime.md)) ; pas de FS / réseau

## Contrats (API REST / gRPC / events UI)

- Runner `filter` : `expression` → `expr::eval_bool` ; JS/Python/Rust →
  `script_runtime` → engine `EvalUserCode`
- `POST …/nodes/:id/test` : même dispatch
- Front : `frontend/src/lib/editor/CodeEditor.svelte` (partagé FT-21)

## Règles métier & sécurité

- Exécution langages via sandbox engine (Wasmtime) — pas de process Boa API
- Pas de fallback magique expression↔JS
- Secrets absents des messages d’erreur

## Critères d’acceptation

- [x] Éditeur CodeMirror (pas textarea nu) + DnD / insertion champs
- [x] Nouveau filtre : défaut `language: expression` ; run OK mini-langage
- [x] `language: javascript` exécute du JS (engine) ; pas de faux positifs `expr`
- [x] `python` / `rust` : exécutés via engine
- [x] Tests engine gated wasm + expr existant
- [x] Campagne : happy filter + `E_EXPR` verts (JS/Py/Rust — FT-16)

## Décisions figées

- Éditeur : **CodeMirror 6**
- Défaut langage nouveau nœud : **`expression`**
- JS / Python / Rust filtre : exécutés via engine (v0 livré)
- Pas de double eval silencieuse expression↔JS
- JSON `config` inchangé ; sandbox = engine FT-05

## Références

- `api/src/expr.rs`, `api/src/script_runtime.rs`, `api/src/runner.rs` (`filter`)
- `frontend/src/lib/editor/CodeEditor.svelte`, `ProcessPanel.svelte`
- FT-18 (UI) ; FT-05 (engine)

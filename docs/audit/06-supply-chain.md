# Audit v0 — Étape 6 : chaîne d’approvisionnement (dépendances)

- **Date** : 2026-11-12 (maj frontend Kit 3 : 2026-11-13)
- **Périmètre** : `api/Cargo.toml`, `engine/Cargo.toml`, workspace `Cargo.lock` (racine), `api/Cargo.lock`, `frontend/package.json`, `frontend/package-lock.json`, locks invités `engine/guests/{js,py,rust}/Cargo.lock`
- **Méthode** : skill `supply-chain-risk-auditor` (analyse manuelle manifests + lockfiles ; collecteur `scripts/collect.py` réservé npm/PyPI/Go — **non exécuté** pour Rust). Scans : `npm audit` exécuté ; `cargo audit` **SKIP** (binaire absent).
- **Hors scope** : `archive/` (référence morte), base CVE exhaustive, audit licences.

## Synthèse exécutive

| Priorité | Sujet | Action recommandée |
|----------|--------|-------------------|
| **P0** | ~~Double `Cargo.lock`~~ **fixé** (lock racine seul) | — |
| **P1** | ~~`cargo audit` CI~~ **fixé** (workflow strict) | Guests WASM : rituel optionnel |
| **P2** | Surface critique **Wasmtime** + **gRPC/TLS** + **crypto réseau** | Veille versions ; bump documenté |
| **P2** | `protoc-bin-vendored` | Confiance sources documentée |
| **P3** | ~~`npm audit` Kit 2 (6 low)~~ **Kit 3 fait** | Résiduel : 4 **low** `deepmerge` via `@sveltejs/vite-plugin-svelte` (pas de fix amont) |
| **P3** | Locks **guests WASM** séparés (boa_engine, etc.) | Inclure guests dans le même rituel `cargo audit` |

---

## Workspace Rust (api + engine)

### Gouvernance des lockfiles

| Fichier | Rôle | État |
|---------|------|------|
| `Cargo.lock` (racine) | Workspace `members = ["api", "engine"]` — **~529 crates** résolus, checksums crates.io, **aucune** dépendance `git+` | **Référence attendue** |
| `api/Cargo.lock` | Lock **local api/** | **DÉRIVE** : arbre différent (ex. dépendance fantôme `boa_engine` listée sous `borderflow-api` ; **absence** de `tonic` / `prost` / `tonic-build` présents dans le manifest actuel) |
| `engine/Cargo.lock` | — | **Absent** (normal si builds via workspace racine) |

**Risque** : un développeur ou un Dockerfile qui `COPY` uniquement `api/` + `api/Cargo.lock` compile un graphe **non représentatif** du produit (dette de sécurité et de reproductibilité).

**Action** : supprimer `api/Cargo.lock` ou le remplacer par symlink/copy systématique depuis la racine après `cargo generate-lockfile` workspace ; documenter « toujours `cargo build` depuis la racine du mono-repo ».

### Épinglage des versions (`Cargo.toml`)

Les manifests utilisent des contraintes **larges** (ex. `actix-web = "4"`, `sqlx = "0.8"`, `wasmtime = "27"`, `tokio = "1"`). Tant que le **`Cargo.lock` racine est versionné et utilisé**, la résolution est déterministe ; sans lock, chaque `cargo update` peut introduire des crates transitivement non revus.

**Recommandation** : conserver le lock racine en CI ; optionnel : resserrer les directes critiques (`wasmtime`, `sqlx`, `actix-web`, `jsonwebtoken`) en `=x.y.z` ou `x.y` selon politique équipe.

---

## API — dépendances directes (`api/Cargo.toml`)

Arbre effectif (lock **racine**, extraits versionnés) :

| Crate | Version lock | Catégorie risque | Motif / signal |
|-------|----------------|------------------|----------------|
| `actix-web` | 4.19.0 | HTTP serveur | Grande surface réseau ; correctifs fréquents |
| `sqlx` | 0.8.6 | DB + TLS (`tls-rustls`) | Requêtes SQL, migrations ; pas d’`openssl` dans le lock (rustls) |
| `jsonwebtoken` | 9.3.1 | Auth crypto | Parsing JWT — classe historiquement sensible |
| `argon2` / `aes-gcm` / `sha2` | divers | Crypto | Standard OWASP ; maintenir à jour |
| `russh` / `russh-sftp` | 0.45.0 / 2.4.0 | Protocole réseau | SFTP client — complexité crypto + réseau |
| `suppaftp` | 6.3.0 | Protocole réseau | FTP (moins courant que d’autres stacks) — **écosystème plus étroit** ; à suivre (maintenance, advisories) |
| `tonic` / `prost` | 0.12.3 / 0.13.5 | gRPC + TLS feature | Pont API → engine |
| `protoc-bin-vendored` | 3.3.0 (build) | **Binaire tiers au build** | Téléchargement / empaquetage `protoc` — supply chain **build-time** |

**Patterns propres** : pas de `path` / `[patch]` vers git dans les manifests audités ; lock racine avec `checksum` sur crates.io.

**Patterns suspects / à creuser avec `cargo audit`** : chemins réseau (FTP/SFTP/HTTP/TLS), JWT, SQL — pas d’indication d’abandon sans scan advisories RustSec.

---

## Engine — dépendances directes (`engine/Cargo.toml`)

| Crate | Version lock | Catégorie risque | Motif |
|-------|----------------|------------------|--------|
| `wasmtime` / `wasmtime-wasi` | 27.0.0 | **Sandbox exécution** | Cœur sécurité produit (WASM utilisateur) — arbre transitive volumineux |
| `tonic` / `prost` | idem API | gRPC | Même ligne que API |
| `tracing` / `tracing-subscriber` | 0.1 / 0.3 | Observabilité | Faible risque supply chain |
| `protoc-bin-vendored` | 3.3.0 | Build-time binaire | Identique API |

**Invités WASM** (hors workspace racine) — locks additionnels :

| Guest | Packages lock (approx.) | Direct notable |
|-------|-------------------------|----------------|
| `engine/guests/js` | ~132 | `boa_engine` 0.20 — moteur JS **dans** le guest |
| `engine/guests/py` | ~281 | (runtime Python guest) |
| `engine/guests/rust` | ~12 | minimal |

**Risque** : quatre graphes Rust (workspace + 3 guests) = **quatre** surfaces à auditer ; `boa_engine` n’apparaît **pas** dans le lock racine mais alimente le JS sandbox côté engine.

---

## Frontend — npm (`frontend/package.json` + `package-lock.json`)

### Gouvernance

- **Gestionnaire** : npm, `package-lock.json` **v3** présent (~53 paquets top-level `node_modules/*`).
- **Pas** de `yarn.lock` / `pnpm-lock.yaml`.
- **Épinglage** : toutes les directes en `^` ; versions **effectives** figées dans le lock (ex. `@sveltejs/kit` **3.2.0**, `adapter-static` **4.0.1**, `vite` **8.3.8**, `vite-plugin-svelte` **7.3.1**).

### Scripts d’installation

| Script | Où | Risque |
|--------|-----|--------|
| `prepare` → `svelte-kit sync \|\| echo ''` | `package.json` racine projet | **Projet** : s’exécute à `npm install` — pas un script tiers malveillant ; accepter ou déplacer vers `postinstall` explicite documenté |
| `preinstall` / `postinstall` tiers | Aucun repéré dans le lock (recherche `scripts` / lifecycle) | **RAS** sur exécution arbitraire tiers au install |

`npm ci --ignore-scripts` **casserait** probablement le flux SvelteKit (sync kit) — **non viable** comme durcissement par défaut sans adapter le pipeline.

### Dépendances directes — concentration / niche

| Groupe | Paquets | Note |
|--------|---------|------|
| SvelteKit stack | `@sveltejs/kit`, adapter-static, vite-plugin-svelte, `svelte`, `vite` | Mainteneurs Svelte core — surface framework |
| CodeMirror | 7 paquets `@codemirror/*`, `@lezer/highlight` | Éditeur code studio — écosystème CodeMirror actif |
| Rete | `rete` + 4 plugins | **Graphe UI niche** (moins massif que React) — vigilance mainteneur / releases ; pas de signal d’abandon dans le lock seul |

### Résultat `npm audit` (2026-11-13) — après upgrade **SvelteKit 3**

```
4 low severity vulnerabilities
```

| Advisory (résumé) | Paquet lock | Sévérité | Note |
|-------------------|-------------|----------|------|
| GHSA-pfhg-q3qv-9q6r / GHSA-27mw-82g8-phjj / GHSA-pxg6-pf52-xh8x | — | — | **Fermés** par montée `@sveltejs/kit` **3.2.0** + `adapter-static` **4.0.1** |
| GHSA-gcqx-w48m-w2h4 — prototype pollution `deepmerge` | `deepmerge` **4.3.1** (transitive, **dev**) | low | Toujours via `@sveltejs/vite-plugin-svelte` **7.3.1** ; **aucune** release `deepmerge` > 4.3.1 ; `npm audit fix --force` propose un downgrade absurde (`kit@0.0.30`) — **ne pas** appliquer |

**Upgrade effectué** (SPA `adapter-static` + `fallback: index.html` conservé) : config Kit déplacée dans `vite.config.ts` ; `$lib` → `#lib` ; `$app/stores` → `$app/state` ; `typescript` **6.0.3**, `vite` **8.3.8**. `npm run check` : 0 erreurs. CI : `npm audit --audit-level=moderate` (exit 0).

**Résiduel** : 4 low `deepmerge` (dev-only, build tooling) — attendre correctif amont `vite-plugin-svelte` / remplacement de `deepmerge`.

---

## Scans automatisés

| Outil | Cible | Résultat |
|-------|--------|----------|
| `cargo audit` | `api/`, `engine/`, workspace | **SKIP** — `cargo audit` non installé (`error: no such command: audit`) |
| `npm audit` | `frontend/` | **Exécuté** (post Kit 3) — 4 vulnérabilités **low** `deepmerge` (voir ci-dessus) ; **0 moderate+** |

### Commandes à intégrer (CI / poste dev)

```sh
# Rust — une fois installé : cargo install cargo-audit
cargo audit --locked                          # depuis racine workspace
(cd engine/guests/js && cargo audit --locked)
(cd engine/guests/py && cargo audit --locked)
(cd engine/guests/rust && cargo audit --locked)

# Frontend
cd frontend && npm audit --audit-level=moderate
```

---

## Plan d’action proposé

1. **Immédiat** : éliminer la dérive `api/Cargo.lock` ; valider que Docker / docs utilisent le lock **racine**.
2. **Court terme** : ajouter `cargo-audit` + `npm audit` au pipeline (seuils documentés dans FT-09 / deploy).
3. **Récurrent** : bump **wasmtime** et **sqlx** sur cycle court ; revue **suppaftp** / **russh** à chaque advisory RustSec réseau.
4. **Moyen terme** : ~~slice upgrade SvelteKit~~ **fait (2026-11-13)** ; suivre fix amont `deepmerge` / `vite-plugin-svelte` pour les 4 low restantes.
5. **Optionnel** : skill collector npm sur `frontend/` (avec `gh auth`) pour métriques mainteneurs Rete — **jugement complémentaire**, pas substitut à `npm audit`.

---

## Limites de cet audit

- Pas de sweep RustSec / OSV sans `cargo audit`.
- Pas de mesure automatisée mainteneurs / staleness (skill collector non appliqué au registre crates.io).
- Les verdicts « abandonné » ne sont **pas** affirmés sans données registry ; seuls les **patterns** (double lock, binaires vendored, stacks réseau/crypto, audits npm) sont signalés.

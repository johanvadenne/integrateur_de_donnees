# integrateur-frontend

Interface web de l'intégrateur de données — SvelteKit (SPA) + Tailwind CSS 4.
Héberge aussi **l'application desktop Tauri v2** (`src-tauri/`, T-145).

## Application desktop (Tauri)

Le même build Svelte, embarqué dans une fenêtre native (WebView2 sur Windows).
L'app desktop est un **client** : au premier lancement, la page de connexion
demande l'**URL du serveur** (persistée, T-146) — toutes les requêtes partent
vers cette instance.

```bash
npm run tauri dev      # développement (fenêtre native + HMR vite)
npm run tauri build    # installeur NSIS dans src-tauri/target/release/bundle/nsis/
```

Prérequis Windows : Rust MSVC + WebView2 (préinstallé sur Windows 11).
Note prod : si l'API restreint CORS (`CORS_ALLOWED_ORIGIN`), autoriser
aussi les origines Tauri (`tauri://localhost`, `http://tauri.localhost`).

## Rôle

- Éditeur visuel de pipelines node-based **Rete.js v2** (T-087) avec onglet
  JSON de secours
- Pages : login, dashboard, projets, statistiques, connexions, plugins, paramètres
- Build statique SPA (`adapter-static`) servi par Nginx en prod, embarqué par Tauri en desktop
- i18n français/anglais (`src/lib/i18n/`)

## Pages disponibles (Sprint 6, 1re partie)

| Route             | Contenu                                                                                                                                                                                                                                                                                    |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `/login`          | Connexion + inscription (JWT, refresh token avec rotation, T-082)                                                                                                                                                                                                                          |
| `/onboarding`     | Création de la première organisation + workspace                                                                                                                                                                                                                                           |
| `/`               | Dashboard : accueil, état API/moteur (T-083/T-084)                                                                                                                                                                                                                                         |
| `/projects`       | Projets du workspace courant : liste, création, suppression (T-086)                                                                                                                                                                                                                        |
| `/projects/{id}`  | Templates du projet : liste, création, suppression                                                                                                                                                                                                                                         |
| `/templates/{id}` | **Éditeur visuel Rete.js** : canvas (zoom/pan/drag/connexions), bibliothèque de nœuds par catégorie avec recherche, panel de propriétés typé par nœud (+ on_error/retries), onglet JSON, versions, **Exécuter**, surbrillance des nœuds pendant l'exécution, console de logs (polling 1 s) |
| `/connections`    | Connexions partagées du workspace (T-111) : formulaire typé PostgreSQL ou JSON libre, secrets chiffrés côté API, test, suppression                                                                                                                                                         |
| `/plugins`        | Plugins WASM (T-112) : upload du module (base64), manifest transformer/v1, liste avec le nom de nœud `plugin/<nom>`, désinstallation                                                                                                                                                       |
| `/settings`       | Paramètres hiérarchiques (T-107/T-108) : onglets Workspace/Instance, badge héritée/surchargée avec origine, surcharge et réinitialisation par clé                                                                                                                                          |

Session : access token en mémoire (15 min), refresh token en localStorage —
rejeu automatique de la requête après refresh sur 401 (`lib/api/client.ts`).
Contexte org/workspace persisté (`lib/stores/context.ts`), sélecteurs dans le header.

### Éditeur visuel (T-087 → T-093)

- `lib/editor/catalog.ts` : catalogue des types de nœuds (catégories, ports,
  champs de config) — **doit refléter** `integrateur-engine/src/nodes.rs`
- `lib/editor/rete.ts` : intégration Rete.js v2 — sérialisation bidirectionnelle
  avec le format de template du moteur (`nodes[].position` incluse), ajout /
  suppression de nœuds, statut d'exécution par nœud
- Import depuis `rete-svelte-plugin/5` (variante Svelte 5 du plugin)

⚠️ Deux pièges de build documentés :

- les options passées à `sveltekit()` dans `vite.config.ts` font ignorer
  `svelte.config.js` → le `preprocess` (SCSS des composants Rete) doit être
  déclaré dans `vite.config.ts` ;
- le point d'entrée racine de `rete-svelte-plugin` cible Svelte 3/4, utiliser `/5`.

## Développement

```bash
npm install
cp .env.example .env    # VITE_API_BASE_URL vers l'API locale
npm run dev             # http://localhost:5173
```

Scripts : `check` (svelte-check), `build`, `preview`, `format` / `format:check` (prettier).
ESLint et Vitest seront ajoutés via `npx sv add eslint vitest` (T-008).

## Structure

```
src/
├── routes/            # pages SvelteKit (SPA, ssr désactivé)
├── lib/
│   ├── api/client.ts  # fetch wrapper vers integrateur-api
│   ├── i18n/          # fr.json, en.json, store de langue
│   └── assets/
└── app.css            # Tailwind 4 (@import "tailwindcss")
```

## Licence

AGPLv3 ou BSL — à finaliser (voir spec §1).

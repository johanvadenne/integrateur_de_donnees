---
name: verify
description: Vérifier un changement de l'intégrateur de données en conditions réelles (stack locale + navigateur headless)
---

# Vérifier l'intégrateur en réel

## Lancer la stack

```powershell
powershell -ExecutionPolicy Bypass -File "integrateur-deploy\dev-start.ps1"
# PostgreSQL (service postgresql-x64-18) + moteur :50051 + API :8081 + vite :5173
# Idempotent. Arrêt : dev-start.ps1 -Stop. Logs : dev-logs.ps1 [-Service api|engine|front]
```

Smoke : `Invoke-WebRequest http://localhost:5173/studio` et `http://localhost:8081/health`.

## Piloter le frontend (changements UI)

Pas de navigateur Chromium/Edge installé (seulement Firefox, inutilisable avec
Playwright). Recette qui marche :

```powershell
mkdir <scratchpad>\verify-ux; cd <scratchpad>\verify-ux
npm init -y; npm i playwright
npx playwright install chromium --only-shell   # ~114 MB, une fois par machine
node drive.js
```

Patterns du script (voir un exemple complet dans le scratchpad d'une session
précédente : `verify-ux2/drive.js`) :

- **Compte frais à chaque run** : /login → bouton « Inscription » →
  displayName + email unique + mdp ≥ 10 car. → /onboarding (org + ws,
  bouton « C'est parti ») → /studio.
- **Créer projet/template** (retour 05 : par MODALES) : bouton « ＋ Nouveau
  projet » → `input[placeholder="Nouveau projet…"]` → bouton « Créer » ; idem
  « ＋ Nouveau template » → /studio/t/{id}. Un template neuf contient déjà un
  graphe d'EXEMPLE (2 nœuds) : compter/cibler en conséquence.
- **Sans passer par l'onboarding** : créer compte + org + workspace (+ connexions)
  via l'API en Node (`fetch`), puis se connecter dans l'UI — les tokens vivent
  en mémoire (pas de localStorage), donc l'UI doit faire son propre login.
- **Canvas** : nœuds custom = `.pnode` (`.label`, `.summary`, `.accent`,
  badge `.run.success|failed|running`) ; canvas = `.editor-canvas`.
- **Drag & drop** : Playwright `dragTo` ne marche pas (HTML5 DnD) — dispatcher
  des `DragEvent` synthétiques avec un même `new DataTransfer()` partagé
  (dragstart sur `button[title="<type>"]` de la bibliothèque, puis
  dragover+drop sur `.editor-canvas` avec clientX/Y).
- **⚠️ Le panneau de propriétés** : champs texte/select écoutent `onchange`
  (blur → `press('Tab')` après `fill()`) ; champs `code`/`json` = **CodeMirror**
  (`.cm-editor`/`.cm-content`, commit débouncé 250 ms → attendre après la frappe).
- **⚠️ Garde dirty** : `beforeNavigate` ouvre un `confirm()` qui BLOQUE toute
  navigation tant qu'un template édité n'est pas publié → publier (Ctrl+S) avant
  de tester la palette/les liens, ou `page.on('dialog', d => d.accept())`.
- **Palette Ctrl+K** : `[role="dialog"] input` (≠ la recherche `type="search"`
  de la bibliothèque) ; commandes = boutons dans le dialog.
- **Champs `<input disabled>`** (email du profil) : lire via `inputValue()`,
  jamais `textContent` (valeurs d'input hors textContent).
- **Créer org/workspace** : `<select>` du header, option `value="__new__"` →
  bascule en `<input>` inline (Entrée valide).
- **Exécution** : bouton « ▶ Exécuter » (publie si dirty), attendre
  `.pnode .run.success` (≤ 45 s), badges « ✓ N ligne(s) · X ms ».
- **Drawer éditeur** : onglets « Console » / « Données (n) » / « Exécutions
  récentes » ; console = `.bg-neutral-900` (2 selects : gravité puis nœud) ;
  aperçu = `table` (colonnes triées alphabétiquement par serde_json).
- **Drawer /ops/executions** : lignes `tbody tr` cliquables → `aside.fixed`
  (le rail d'espaces est AUSSI un `aside` — toujours qualifier).
- **Nœud déposé** : son label vient du catalogue (« PostgreSQL »), pas de
  l'entrée de bibliothèque (« Connexion ») — cibler par index (`.pnode` derniers
  du DOM), pas par texte.
- **Tiroir de config** : onglets verticaux à GAUCHE (`.w-32`), contenu à droite ;
  le tiroir est `div[style*="height"]` (hauteur redimensionnable, poignée
  `div[role="separator"]`).
- **Vue JSON** : le bouton « JSON » existe AUSSI dans la bibliothèque
  (`parser/json`) → `.first()` ; le contenu se lit sur `textarea.resize-none`
  (les textareas du tiroir passeraient devant avec `.last()`). Basculer
  visuel↔JSON sérialise le canvas : c'est le moyen simple d'asserter la config
  d'un nœud et le nombre d'arêtes.
- **Connecteur tabulaire** : selon que la source a un schéma détecté, la table
  est un `<select>` OU un `<input>` — cliquer « Saisir manuellement » d'abord
  rend le test déterministe.
- **Tracer une connexion** : `.socket` dans le `.pnode` (le plus à gauche =
  entrée, le plus à droite = sortie) + mouse.move/down/move/up. Les garde-fous
  (retour 06) refusent une arête après un nœud en écriture / avant un nœud en
  lecture, avec un toast.
- Collecter `page.on('console'|'pageerror'|'dialog')` — un dialog inattendu
  = garde dirty déclenchée, c'est un finding.

## Vérifier l'API seule

Scénario PowerShell : register via POST /api/auth/register → token →
enchaîner les endpoints (voir integrateur-api/docs/api.md). Les listes
projets/templates/exécutions sont paginées `{items,total,...}` ;
GET /api/templates/{id} renvoie `{template, latest_version}` (pas à plat).

## Pièges

- Ports : API sur **8081** (8080 occupé sur cette machine), vite :5173 (IPv6 →
  utiliser `localhost`, pas 127.0.0.1).
- `vite.config.ts` modifié → vite dev se relance seul (quelques secondes).
- Les .ps1 accentués doivent être UTF-8 **avec BOM** (PowerShell 5.1).

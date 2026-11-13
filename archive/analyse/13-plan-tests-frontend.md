# Plan de tests exhaustif — Frontend (`integrateur-frontend`)

> Catalogue de cas de test pour l'intégration continue, **ancré sur le code réel**.
> Complète la [stratégie de tests](10-strategie-de-tests.md). Voir aussi
> [API](11-plan-tests-api.md) et [moteur](12-plan-tests-moteur.md).

## Constats préalables (prérequis)

- **Aucun framework de test installé** : ni `vitest`, ni `@playwright/test`, ni `@testing-library/svelte`, ni `axe-core`. Socle CI à créer (deps + `vitest.config`/`playwright.config` + intégration `vite.config.ts`). Stack : Svelte 5 (runes), SvelteKit adapter-static (SPA, `ssr=false`), Tauri 2, Rete.js v2, CodeMirror 6.
- 🔴 **Bug i18n confirmé** : `templates.confirm_delete` **dupliqué** dans `fr.json` **et** `en.json` (lignes 555 & 557) — la 2ᵉ valeur écrase la 1ʳᵉ. Test « pas de doublon » rouge tant que non corrigé. Par ailleurs 580 clés de chaque côté, ensembles fr/en **identiques**.
- **9 `confirm()` natifs** (peu testables) : `admin/connections:90`, `admin/members:56`, `admin/organization:88`, `admin/plugins:65`, `ApiPublishModal:98`, `studio/+page:116`, `ShareModal:65`, `ops/schedule:108` & `:169`.
- **`data-testid` quasi absents** (seulement `login` `password-gauge` et `CanvasNode` `node`/`input-`/`output-`) → sélecteurs par rôle/label/texte, à compléter.
- **`slugify` vit dans `ApiPublishModal.svelte:44`** (pas dans `schedule.ts`). **`buildCron` ne gère PAS `once`** (traité dans `ScheduleBuilder`). Conversions de fuseau via `new Date()`/`Date.now()` → **figer TZ + horloge** dans les tests (DST).
- **`Modal.svelte` sans focus-trap** (autofocus + Échap + clic-fond seulement). **Tauri CSP `null`**.

---

## A. Tests unitaires (Vitest)

### A.1 `schedule.ts` — `buildCron` (TZ + horloge figées)
- hourly minute défaut `"0 * * * *"` ; minute renseignée `"30 * * * *"` ; `|| 0` sur falsy.
- daily `"09:00"`→`"0 8 * * *"` (UTC via `localToUtc`) ; minutes non nulles.
- weekly `weekday:1`→`dow` UTC recalé ; **franchissement de minuit** (TZ +14/-10 + `23:30`/`00:30`) décale `dow`.
- custom → expression brute ; **once** → tombe en `default` (documenter) ; mode inconnu → `f.expression` ; `WEEKDAYS==[1,2,3,4,5,6,0]`.

### A.2 `schedule.ts` — `cronToText`
- non-5-champs → brut ; dom/mon ≠ `*` → brut ; every_hour/every_day/every_week (heure **locale** reconvertie) ; `dow="7"`→`d%7` ; repli motif inconnu → brut ; stub `t=(k)=>k` pour asserter les clés ; round-trip buildCron→cronToText.

### A.3 `slugify` (ApiPublishModal — à extraire ou tester via composant)
- minuscules + espaces→tirets ; accents NFD supprimés ; spéciaux collapsés ; tirets de bord retirés ; troncature 48 ; repli `"pipeline"` si vide.

### A.4–A.6 `editor/rete.ts`
- **sérialisation** : round-trip load→serialize (id/type/config/position arrondie) ; positions défaut `x=64+i*256,y=128` ; ports défaut output/input ; edges invalides ignorés ; `serialize` arrondit + omet `error_handling` vide ; `load` n'émet pas `onChange` (flag `loading`).
- **addNode/removeNode** : id `<short>_<base36>` ; offset centre `(counter%5)*20` ; drop client→canvas via `area.transform` ; removeNode retire d'abord les connexions.
- **changeNodeType** : conserve id/position/config, maj label/accent ; **supprime les connexions vers un port disparu** (if_else true/false → filter output) ; ajoute nouveaux ports ; retire obsolètes ; `height=76+max(in,out)*24` ; type inconnu→`nodeDefOrFallback` ; join (left/right)→map (input).

### A.7 `editor/catalog.ts`
- `nodeDef`/`nodeDefOrFallback` (plugin→script, inconnu→transform) ; `CONNECTOR_SERVICES` exclut file_read/file_write/http_request ; `hidden` sur services + `LIBRARY_ENTRIES` (nœud « Connexion » après http_request) ; `TABULAR_CONNECTORS` = 10 ; icônes cohérentes ; `summarizeConfig` (un cas par summarizer + connecteur générique `→` si write + repli + tolère exceptions).

### A.8 `api/client.ts`
- GET/POST/PUT/DELETE : `Content-Type`+`Authorization` si token ; body stringifié sauf undefined ; 204/corps vide→undefined ; JSON parsé ; erreur→`ApiError` (status/code/message) ; payload non-JSON→code `'unknown'` ; **401→refresh+rejeu unique** ; 401 sur `/api/auth/*`→pas de refresh (anti-récursion) ; refresh échoue→ApiError d'origine ; pas de double rejeu ; `getBaseUrl` préfixe ; `apiHealth`.

### A.9 `stores/auth.ts`
- login OK (access en mémoire, refresh en localStorage, user set) / KO (message, rien stocké) ; register OK/KO (`display_name||undefined`) ; `tryRefresh` sans refresh→false / OK (rotation) / KO→`clearSession` ; `restoreSession` court-circuit si déjà présent sinon délègue ; logout (POST si refresh, erreur avalée, clearSession) ; persistance localStorage.

### A.10–A.13 autres stores & guard
- `guard.ensureReady` : non authentifié→`/login` ; sans contexte→`/onboarding` ; prêt→true.
- `context` : 0 org→false ; restaure org sauvegardée/`orgs[0]` ; 0 workspace→false ; `selectOrg`/`createOrg`/`createWorkspace` ; abonnements localStorage.
- `tabs` : loadTabs (JSON invalide→[]) ; openTab nouveau/existant ; closeTab (voisin) ; persist si workspaceId.
- `draft` (save/load/clear/scan, quota avalé) ; `instance` (isDesktop, getBaseUrl priorité, setBaseUrl trim) ; `theme` (initial, toggle PUT+data-theme, sync ignoré si choix local) ; `prefs` (wsTint) ; `toast` (auto-dismiss fake timers) ; `nodeClipboard` (structuredClone, marker `borderflow/nodes@1`, format étranger→null).

### A.14 i18n — complétude
- 🔴 mêmes clés fr/en ; **aucune clé dupliquée** (re-parse brut → signale `templates.confirm_delete`) ; aucune valeur vide ; **toutes les clés `$t('…')` du code existent** (fr+en) ; fallback `index.ts` (fr→en→clé) ; locale init localStorage défaut fr.

---

## B. Tests de composants (Testing Library / Svelte)

- **ScheduleBuilder** : 5 modes ; preset→spec (hourly/daily/weekly cron, once run_at) ; champs conditionnels ; custom brut ; once vide→`run_at:''` ; pré-remplissage édition cron/once ; aperçu `cronToText` ; `aria-label` du select.
- **TriggersPanel** : liste vide ; toggle création ; cron (expression+hint) ; webhook (secret affiché une fois) ; file_watcher (path+pattern) ; db_listen (channel) ; connector_watch ftp/sftp (path+pattern), imap (mailbox), google_drive (folder_id si non vide), discord (channel_id), gmail/telegram (aucun champ spécifique) ; `sourceConnections` filtre par `WATCH_SOURCES` (repli toutes) ; poll_interval 15–3600 ; création→toast+reload ; toggle/remove ; `describe` par type ; erreur chargement ; next_run_at si activé.
- **ConnectorPanel** : select connexions du même service + `＋` (ConnectionFormModal) ; messages 0 connexion / pick_connection_first ; introspection loading/unavailable→repli manuel ; mode read/write selon capabilities ; sources par profil (postgres 3, snowflake query, mongo table) ; query textarea ; table via schéma (Baserow id) sinon manuel ; colonnes cochées (tout coché retire `columns`) ; schéma figé `__schema`/`refreshSchema` ; `addedColumns`→bandeau ; limit ; write target (postgres 3, autres table) ; insert/upsert (conflict_key) ; procedure (args from field/const, coerce) ; mapping (préremplit, ignore/field/const, reset, tri) ; `coerce` (bool/number/texte) ; bascule detection/manual ; `set` supprime clé si vide + `rev` + onChange.
- **ConnectionFormModal** : création DB (ports défaut par type : mysql 3306, sqlserver 1433, mongodb 27017, redis 6379, ftp 21, sftp 22, imap 993) ; type file (path) ; types JSON (templates config/credentials) ; `onTypeChange` renomme si nom vide/label connu ; hint contextuel ; **test avant enregistrement** (pending→ok/ko+durée) ; édition type désactivé ; **édition sans re-saisie secret** (password vide→PUT sans `credentials`, `/test` sans body) ; édition avec nouveau secret→PUT inclut credentials ; nom requis ; JSON invalide→erreur ; save OK (toast+close+onSaved) ; `buildPayload` DB ; réinit à l'ouverture.
- **NodeProperties** : rendu par `kind` (text/number/textarea/select/code/json ; select `''`→auto) ; code/json monte CodeEditor (JSON invalide→jsonErrors) ; repli « Config (JSON) » ; `pipeline/call` (select templates du ws, exclut courant) ; sélecteur de service (`onChangeType`) ; onglets tabulaires (reset à connexion) ; on_error (stop supprime/continue pose) ; retry (≤0/NaN supprime) ; run modes (upto, pinned désactivé sans pinnedInput, custom JSON invalide/tableau requis) ; `setField` (NaN ignoré, parse json, vide→delete).
- **NodeInspector** : onglets (deps/info `ready:false`) ; breakpoint toggle ; Variables (ajout nom nettoyé/refus vide/doublon, édition type/défaut, suppression) ; bindField/unbindField (`{{var.x}}`) ; sorties typées `outputColumns` ; `__output` toggle ; deps (usedConnection/calledTemplate/usedVariables/callers) ; info (dates/version/hash/historique) ; logs (dernière exécution, filtre node_id, exclut preview/checkpoint, download JSONL) ; test connexion + `checkDrift` ; `launchTest` (JSON invalide→erreur, dry-run, verbosité 0/1/2) ; schedule monte TriggersPanel ; remove.
- **NodeLibrary** : catégories si nœud visible ; recherche label OU type ; clic→onAdd ; drag `application/x-node-type` ; nœud « Connexion » unique ; bandeau couleur.
- **CodeEditor** : montage CodeMirror (js/json) ; commit débouncé 250 ms ; flush au teardown ; sync externe sans focus (pas d'écrasement avec focus) ; invalide→classe rouge.
- **Modal** : autofocus 1ᵉʳ champ ; Échap ferme ; clic-fond ferme / clic contenu non ; ✕ ferme ; `role="dialog"`/`aria-modal` ; 🔴 **manque focus-trap** (test attendu-échec) ; overlay `role="button"` (anti-pattern a11y).
- **CommandPalette** : Ctrl/Cmd+K ouvre/ferme ; focus input ; recherche floue templates+navigation ; ↓/↑ bornées ; Entrée exécute+ferme ; Échap ; survol met selected ; recherche remet selected=0 ; groupes ordonnés ; liste vide→`—` ; clic template ouvre onglet+goto.
- **Create*/Copy*** : create désactivé si nom vide/busy ; submit OK (toast+oncreated+reset+close) / KO (toast, busy=false finally) ; CreateProject (description `||undefined`) ; CreateTemplate (rien si projectId absent) ; CopyProject (cibles=ws de l'org sauf source, « aucune cible », résultat) ; CopyTemplate (projets du ws cible, select désactivé si vide) ; réinit à l'ouverture.
- **NotificationBell** : polling 30 s ; badge `9+` ; dropdown liste/vide ; markAllRead ; openItem (marque lu si non lu) ; erreurs silencieuses ; cleanup onDestroy.
- **ContextSelects** : sélection org→selectOrg / `＋`→CreateOrgModal (restaure valeur) ; workspace idem ; pastille couleur ; badge onglets (pluriel).
- **Toasts / SpaceRail / CanvasNode** : styles par kind + dismiss ; 3 espaces + actif, logo org/marque, menu (profil/locale/thème/ws_tint/logout) ; bandeau accent, icône, résumé, ports (`data-testid`), badge exécution (running/success/paused/failed), breakpoint, pluriel row/rows (props legacy `runes={false}`).

---

## C. Tests E2E (Playwright) — backend réel ou `page.route('**/api/**')`

- **Auth/onboarding** : inscription (jauge `password-gauge`, refus strength<2, refus mismatch) ; login OK→/studio / KO (message) ; desktop champ URL serveur ; onboarding (sans org→création→/) ; logout→/login ; garde (accès direct non authentifié→/login) ; session expirée (401+refresh KO→déconnexion).
- **Contexte/navigation** : ws→projet→template ; bascule org/ws recharge ; onglets (ouverture/fermeture/persistance) ; palette Ctrl+K ; redirections legacy (307).
- **Édition pipeline** : ajouter nœud (clic+drag) ; relier sockets ; configurer ; changer type Connexion (ports réalignés) ; supprimer + multi-sélection rectangle ; copier/coller (dont entre onglets) ; undo/redo (canUndo/canRedo) ; bascule visual/JSON (copier/télécharger, JSON invalide→erreur) ; brouillon autosauvegardé (restauré) ; Ctrl+S (crée version ; aucun changement→toast no_changes par hash) ; import/export (refus non-template).
- **Exécution/résultats** : exécuter (Ctrl+Entrée) console live + badges + toast ; onglet Données (aperçu par nœud) ; onglet Exécutions (reprise d'échec) ; clic console→focus nœud ; filtres console ; nœud-par-nœud (upto/pinned/custom) ; **debug pas-à-pas** (breakpoint, WS, step/continue/stop — mock WS).
- **Publication/partage/planif** : ApiPublishModal (slug, secret une fois, pause/retrait confirm) ; ShareModal (ajout/changement/retrait confirm, erreurs toast) ; ScheduleBuilder (cron daily/weekly, once) ; /ops/schedule (builder/preset, éditer, activer/désactiver, supprimer confirm ; presets cron only).
- **Connexions** : créer+tester (ports défaut, test avant save) ; éditer sans re-saisir secret ; supprimer confirm ; OAuth (bouton→authorization_url ; retour ?oauth=connected/error ; config fournisseur admin).
- **Ops** : /ops (tuiles en cours/échecs/succès 7j, reprise, polling 10 s) ; /ops/executions (pagination+filtres, drawer timeline+logs, reprise, live count) ; /ops/executions/[id] ; /ops/logs (arbre par nœud entrée/logs/sortie/métriques, temps réel) ; /ops/stats (période 7/30/90, barres empilées, donut, durée, top pipelines/erreurs, états vides).
- **Admin** : /admin/organization (renommer, logo downscale/refus>10 Mo, couleur, inviter/retirer confirm, créer ws/org) ; /admin/members (ajout email+rôle, changement, retrait confirm pas soi-même) ; /admin/connections (+oauth-providers) ; /admin/plugins (installer .wasm base64/pattern nom, désinstaller confirm) ; /admin/settings (scope ws/instance, override/reset, hérité vs surchargé) ; /admin/audit (rendu) ; /profile (mot de passe→révoque→logout, sessions actives).

---

## D. Accessibilité (axe)

- Scan axe par page (login/onboarding/studio/studio-t/ops+sous-pages/admin/profile) → 0 violation critique.
- Navigation clavier du canevas (`role="application"` + `aria-label`) : ajout/sélection/suppression au clavier.
- `aria-label` des boutons-icône (✕/✎/↻/⧉/⬇/●/⛶/‹›/🔔/toggles) présents et traduits.
- Focus-trap des modales (Modal 🔴 attendu-échec, CommandPalette) ; contraste **clair + sombre** (`data-theme`, badges) ; overlay `role="button"` signalé ; labels de formulaire associés ; `<title>` sur SVG stats.

---

## E. Négatif / edge / Tauri

- Erreurs API affichées (bandeaux/toasts) ; états vides (`*.empty`, `stats.no_data`, `preview.empty`) ; états de chargement (spinners/pulse) ; session expirée (401→refresh KO) ; formulaires invalides (mots de passe min 10/mismatch/strength, email requis, nom requis, JSON invalide) ; quota localStorage plein avalé ; presse-papiers indisponible→repli sans crash ; les 9 `confirm()` (stub true/false) ; **Tauri** (chargement app 1280×800, `isDesktop`, champ URL serveur ; **CSP null** → alerte config ; capabilities `core:default` seulement).

---

## F. Manques de testabilité (prérequis CI)

1. Installer Vitest (+jsdom/happy-dom), @testing-library/svelte + jest-dom, Playwright, @axe-core/playwright.
2. Extraire dans des modules testables : `slugify`, `coerce`, `passwordScore`, `describe`, helpers `summarizeConfig` (aujourd'hui internes aux composants).
3. Remplacer les **9 `confirm()`** par une modale applicative (testabilité + a11y).
4. Ajouter des **`data-testid`** stables (canvas, barre d'outils studio, lignes de tableaux, champs de modales).
5. Rete/WebSocket/CodeMirror : tests d'intégration (DOM réel) ; mocker le WS de debug ; exposer `createPipelineEditor` injectable.
6. Figer `TZ`+horloge (`schedule.ts`) ; idéalement injecter `now()`.
7. Mocker `global.fetch` (auth.ts fait du fetch direct hors client).
8. **Corriger le doublon i18n** `templates.confirm_delete` (lignes 555/557 fr+en) avant que le test « pas de doublon » passe.

---

Note : `DataPreview` n'est pas un composant séparé — l'aperçu est rendu **inline** dans `studio/t/[id]/+page.svelte` (onglet « data »), à tester là.

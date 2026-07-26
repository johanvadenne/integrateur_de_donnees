# Fonctionnalité & simplicité d'usage

> Grille de lecture : l'utilisateur est **pressé et fainéant**. Chaque clic, chaque
> champ obligatoire, chaque étape de config est un coût. On récompense les valeurs
> par défaut intelligentes, les assistants et le « ça marche tout seul ».
>
> _Note : exploration ciblée (onboarding, studio, client API, garde de session,
> stores). Les composants listés ci-dessous existent dans le code mais n'ont pas
> tous été lus en détail — points « à approfondir » signalés._

## Ce qui est déjà bon pour un utilisateur pressé

- **Onboarding court** : 2 champs (organisation + workspace), avec fallback « Principal » si le workspace n'est pas nommé ([onboarding/+page.svelte:26](../integrateur-frontend/src/routes/onboarding/+page.svelte#L26)).
- **Test de connexion** (« tester avant de créer », y compris sur un brouillon non enregistré) et **introspection de schéma** pour préconfigurer un nœud — excellent pour éviter la config manuelle ([connections.rs:319](../integrateur-api/src/handlers/connections.rs#L319), [connections.rs:273](../integrateur-api/src/handlers/connections.rs#L273)).
- **Import / export / copie** de templates et de projets, avec validation du fichier importé ([studio/+page.svelte:97](../integrateur-frontend/src/routes/studio/+page.svelte#L97)).
- **Palette de commandes** (`CommandPalette.svelte`) et **onglets** — gains pour l'utilisateur au clavier.
- **États vides explicites** (« aucun projet », « aucun template ») plutôt que des pages blanches ([studio/+page.svelte:190](../integrateur-frontend/src/routes/studio/+page.svelte#L190)).
- **Versionnage + rollback** des templates, **debug pas-à-pas**, **planification** (ScheduleBuilder + presets), **déclencheurs** (cron / webhook / watch) : couverture fonctionnelle riche.
- **Refresh + rejeu automatique** sur 401 : la session ne « saute » pas sous les doigts de l'utilisateur ([client.ts:49](../integrateur-frontend/src/lib/api/client.ts#L49)).
- **i18n** FR/EN en place.

## Frictions & pistes d'amélioration (priorisées)

### Important — « le premier workflow qui marche »

1. **Onboarding → premier workflow guidé.** Après création de l'org/workspace,
   l'utilisateur est déposé sur `/` sans main tendue. Proposer juste après :
   *« Partez d'un modèle »* (galerie de templates prêts à l'emploi) **ou**
   *« Connectez une source »* (assistant en 1 écran). Objectif : une automatisation
   fonctionnelle en < 2 min sans lire de doc.
   _À approfondir : existe-t-il déjà une bibliothèque de templates mise en avant ?_

2. **Auto-remplissage de l'onboarding.** Pré-remplir le nom d'organisation
   (ex. domaine de l'email : `@fleurymichon.fr` → « Fleury Michon ») et rendre le
   champ workspace facultatif (déjà « Principal » en fallback). Idéalement : bouton
   *« Créer avec les valeurs par défaut »* en un clic ([onboarding/+page.svelte:24](../integrateur-frontend/src/routes/onboarding/+page.svelte#L24)).

3. **OAuth en un clic.** Le parcours OAuth (start → consentement → callback) est en
   place ([oauth.rs](../integrateur-api/src/handlers/oauth.rs)) : s'assurer que côté
   UI c'est *un seul bouton « Se connecter avec X »* qui nomme et crée la connexion
   automatiquement, sans formulaire préalable.

### Confort — réduire les clics

4. **Valeurs par défaut des nœuds.** Pour chaque connecteur, pré-remplir les champs
   courants (port, `operation: read`, `format` déduit de l'extension — déjà fait
   côté moteur [connectors.rs:302](../integrateur-engine/src/connectors.rs#L302)).
   Étendre ces défauts jusqu'à l'UI (`NodeProperties.svelte`).

5. **Découvrabilité des nœuds.** Vérifier que `NodeLibrary.svelte` offre recherche +
   catégories + favoris/récents, et le drag-and-drop depuis la bibliothèque vers le
   canevas (`editor/`). _À approfondir._

6. **Dupliquer un nœud / une connexion.** La copie existe pour projets/templates ;
   l'offrir aussi au niveau nœud et connexion (réutilisation rapide).

7. **Planification : privilégier les presets.** `ScheduleBuilder` + `schedule-presets`
   existent : s'assurer que l'écran met en avant *« toutes les heures / tous les
   jours à 8 h / tous les lundis »* et masque le cron brut derrière un mode avancé.
   _À approfondir._

8. **Feedback d'exécution.** Toasts présents ([toast.ts](../integrateur-frontend/src/lib/stores/toast.ts)).
   Vérifier partout : états de chargement (spinners/skeletons), messages d'erreur
   *actionnables* (« la connexion X a échoué → Tester / Modifier »), et un lien
   direct vers les logs d'exécution en cas d'échec.

9. **Confirmation de suppression.** `confirm()` natif est utilisé
   ([studio/+page.svelte:70](../integrateur-frontend/src/routes/studio/+page.svelte#L70)) :
   remplacer par une modale cohérente avec le reste de l'UI (le `confirm()` du
   navigateur casse le style et l'i18n).

### Accessibilité / cohérence

10. **Boutons-icônes sans libellé accessible.** Les actions `⧉`, `⬇`, `✕` n'ont
    qu'un `title` ([studio/+page.svelte:243](../integrateur-frontend/src/routes/studio/+page.svelte#L243)) :
    ajouter `aria-label` et un focus visible clavier. Vérifier la navigation clavier
    de l'éditeur de nœuds.

11. **Cohérence du vocabulaire.** Uniformiser « template / modèle / pipeline / workflow »
    entre code, UI et i18n (`fr.json`/`en.json`) — plusieurs termes cohabitent.

### Fonctions à valider comme présentes

- Recherche globale (projets/templates/connexions) — au-delà de la palette ?
- « Dry-run » / test d'un seul nœud : côté moteur c'est supporté (`target_node_id`,
  `target_input_json`, [grpc.rs:69](../integrateur-engine/src/grpc.rs#L69)) — vérifier
  l'exposition UI (« exécuter jusqu'ici / ce nœud seul »).
- Notifications in-app présentes (`NotificationBell.svelte`, endpoints inbox).

---

# Compléments — revue approfondie de l'éditeur (2026-07-20)

> Revue détaillée de l'éditeur de workflow (`src/lib/editor/`, `studio/t/[id]`),
> des composants, des routes admin/ops et de l'i18n.

**L'éditeur est mûr et bien pensé** : autosave de brouillon débouncé, undo/redo,
**exécution nœud-par-nœud (dry-run réel, 3 modes)**, debug pas-à-pas, snapping grille,
ajout par clic **ou** drag & drop, palette Ctrl+K, **nouveau template = graphe
exemple fonctionnel** (excellent défaut). Les frictions ci-dessous sont ciblées.

## Important

1. **Connecteurs non tabulaires : id de connexion à taper à la main.** Seuls les
   connecteurs `TABULAR_CONNECTORS` ([catalog.ts:788](../integrateur-frontend/src/lib/editor/catalog.ts#L788))
   ont le `ConnectorPanel` avec **menu déroulant de connexions + bouton créer**.
   Tous les autres (Gmail, Telegram, FTP, SFTP, IMAP, Discord, Teams, Outlook,
   Drive, Sheets, Reddit, OAuth) affichent un champ texte « Connexion (id) » où il
   faut **coller un UUID** ([NodeProperties.svelte:237](../integrateur-frontend/src/lib/components/NodeProperties.svelte#L237)).
   C'est l'exact inverse de « fainéant ».
   → Étendre le sélecteur (dropdown + création inline filtrée par `connector_type`)
   à **tous** les connecteurs.

2. **Le `ScheduleBuilder` convivial n'est pas utilisé dans l'éditeur.**
   `TriggersPanel` propose un **champ cron brut** (`0 */6 * * *`,
   [TriggersPanel.svelte:214](../integrateur-frontend/src/lib/components/TriggersPanel.svelte#L214)),
   alors que `ScheduleBuilder` (presets « toutes les heures / chaque jour / … », cron
   caché en avancé) n'est branché que dans `ops/schedule`. Planifier depuis le
   pipeline oblige donc à écrire du cron.
   → Réutiliser `ScheduleBuilder` dans `TriggersPanel` pour le type `cron`.

3. **« Dupliquer un nœud » : absent.** `rete.ts` a `addNode`/`removeNode`/`changeNodeType`
   mais pas de duplication ni copier/coller. C'est la fonction la plus attendue par
   un utilisateur qui reconfigure des nœuds similaires.
   → `Ctrl+D` / clic-droit « Dupliquer » recopiant type + config.

4. **9 `confirm()` natifs** incohérents avec `Modal.svelte` (studio, ShareModal,
   ApiPublishModal, ops/schedule, admin/plugins, admin/organization, admin/members,
   admin/connections). Le `verify/SKILL.md` note même qu'ils bloquent l'automatisation
   navigateur. → Un composant `ConfirmDialog` réutilisable.

5. **Vocabulaire « template » vs « pipeline » pour le même objet.** Gestion/CRUD dit
   « template », l'éditeur/partage/publication/exécution dit « pipeline ». Deux mots
   = charge cognitive. → Unifier sur « pipeline » côté UI, réserver « template » au code.

## Confort

6. **Canvas non navigable au clavier** (`role="application"` posé mais ajout/liaison
   en drag-only) — a11y. Ajouter `aria-label` aux boutons purement iconographiques
   (recadrage, undo/redo, drawer) : `aria-label` n'apparaît que ~6 fois dans tout le code.
7. **Focus-trap absent** dans `Modal.svelte` (Tab sort de la modale) ; autofocus + Échap OK.
8. **Pas de skeleton/spinner** au chargement du template ni des tableaux (le canvas
   apparaît d'un coup, titre `'…'`). Les tests/introspection de connexion, eux, ont un `animate-pulse`.
9. **Bouton « Enregistrer le nœud » potentiellement trompeur** : la config est déjà
   committée sur `onchange`/blur ([NodeProperties.svelte:424](../integrateur-frontend/src/lib/components/NodeProperties.svelte#L424)).
   → Retirer ou renommer en indice « appliqué automatiquement ».
10. **Chaque exécution manuelle republie une version immuable** même sans message →
    l'historique se pollue. → Distinguer « exécuter le brouillon » (éphémère) de « publier ».
11. **Dette i18n** : clé `templates.confirm_delete` **définie deux fois** (fr.json:444 & 446,
    la 1ʳᵉ est écrasée) ; textes obsolètes décrivant l'éditeur visuel comme « à venir »
    (`editor.json_hint`) et clés mortes (`editor.save`, `editor.draft_*`). → Dédupliquer/purger.
12. **Favoris/récents** partiels (onglets seulement) et **recherche globale** limitée
    (la palette couvre templates + navigation, pas connexions/exécutions/nœuds).

## Points déjà bons (confirmés)

- Dry-run d'un nœud exposé (`run_node`, modes upto/pinned/custom), undo/redo,
  recherche dans la bibliothèque, import/export/copie JSON, débounces bien réglés
  (CodeEditor 250 ms, autosave 800 ms), `CommandPalette` clavier complet, bons
  défauts dans `ConnectionFormModal` (host/port/templates JSON pré-remplis).

### Top priorités UX (coût/impact)
1. Sélecteur de connexion pour **tous** les connecteurs (pas que tabulaires).
2. `ScheduleBuilder` dans `TriggersPanel` (fin du cron brut dans l'éditeur).
3. « Dupliquer un nœud » (Ctrl+D).
4. `ConfirmDialog` à la place des 9 `confirm()`.
5. Unifier le vocabulaire + nettoyer l'i18n.

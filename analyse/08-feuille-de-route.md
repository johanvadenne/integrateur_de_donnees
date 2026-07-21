# Feuille de route — Intention (A) → Auto-réparation (B) → Souveraineté (D)

> Traduction opérationnelle des paris A, B, D de la [vision stratégique](07-vision-strategique.md).
> Séquence : **A d'abord** (basculer l'usage vers « décris, ne dessine pas »), **B ensuite**
> (rendre l'intégration fiable sans surveillance), **D en bouquet final** (tout cela, chez le
> client, sous son contrôle). Une **Phase 0** de fondations conditionne le reste.
>
> Les durées sont des **ordres de grandeur** (équipe réduite), pas des engagements. Chaque jalon
> distingue **ce qui existe déjà** (à réutiliser) de **ce qu'il faut construire**, et porte un
> **critère de sortie** vérifiable.

---

## Principe de séquencement

1. **Fondations avant tout** : trois briques transverses (abstraction IA, lignage/sémantique,
   observabilité) + le langage d'expressions en AST. Sans elles, A est fragile et B impossible.
2. **A avant B** : on ne peut réparer automatiquement (B) que des pipelines dont la structure est
   comprise par la machine — ce que la génération par intention (A) impose de formaliser.
3. **D à la fin** : la souveraineté n'est pas un module, c'est un **durcissement + un swap de
   fournisseur IA + un packaging**. Elle capitalise A et B ; la faire trop tôt figerait des choix.
4. **Un chantier parallèle** : le passage au **streaming** du moteur (perf) court en fond ; il
   n'est bloquant que pour les gros volumes on-prem (fin de D).

```
Phase 0  Fondations ───────────────┐
             │                      │
Phase 1  A. Intention  ────────────┤ (dépend de F1, F4)
             │                      │
Phase 2  B. Auto-réparation ───────┤ (dépend de A, F2, F3)
             │                      │
Phase 3  D. Souveraineté ──────────┘ (dépend de A, B, sécurité, streaming)

Track //  Streaming moteur (perf) ····· bloquant pour D3/D4 à l'échelle
```

---

## Phase 0 — Fondations *(≈ 6-8 semaines, en partie parallélisable)*

Objectif : poser les couches sans lesquelles A et B seraient bricolés.

### F1 — Couche d'abstraction IA + évaluations
- **Existe** : rien (aucun appel IA aujourd'hui).
- **À construire** : une interface `LlmProvider` (générer, structurer, expliquer) avec
  implémentation **API Claude** en premier ; sorties **structurées/validées** (schémas JSON,
  réessai sur non-conformité) ; un **harnais d'évals** (jeux de prompts → sorties attendues) pour
  mesurer les régressions ; budgets de coût/latence et journalisation.
- **Pourquoi maintenant** : conditionne A **et** le swap vers un modèle **local/souverain** en D
  (le reste du code ne doit jamais appeler un fournisseur en dur).
- **Sortie** : un service interne appelable, testé par évals, fournisseur interchangeable par config.

### F2 — Lignage & capture sémantique
- **Existe** : introspection multi-connecteurs (`introspect.rs`), aperçus de données (`DataPreview`),
  logs JSONL par exécution (`executor.rs`). Ces signaux sont aujourd'hui **jetés** après usage.
- **À construire** : **persister** pour chaque exécution *quelles sources/colonnes* entrent et
  sortent de chaque nœud (lignage), et un **catalogue** de schémas introspectés horodatés (snapshots).
- **Pourquoi maintenant** : c'est gratuit à capturer aujourd'hui, et c'est la matière première de
  B (détection de dérive) et de la future couche sémantique (Pari C). Ne pas la capturer = dette.
- **Sortie** : tables `schema_snapshots` + `execution_lineage` alimentées à chaque run.

### F3 — Socle d'observabilité structuré
- **Existe** : logs JSONL, statuts d'exécution, métriques partielles (`rows_processed`,
  `bytes_processed`), stats SQL (`stats.rs`).
- **À construire** : **temps + volume + statut par nœud** structurés (pas seulement par exécution),
  exposés à l'API et au front. Base des pipelines auto-réparants et de l'alerting proactif.
- **Sortie** : chaque nœud d'un run expose durée/lignes/octets/erreur consultables.

### F4 — Langage d'expressions en AST + fonctions
- **Existe** : mini-évaluateur `expr.rs` (comparaison/logique, re-parsé à chaque ligne).
- **À construire** : parsing **une fois en AST**, **arithmétique + bibliothèque de fonctions**
  (chaînes/nombres/dates/logique) — cf. [doc 06 §1.1](06-fonctionnalites-evolution.md).
- **Pourquoi ici** : prérequis de A1 (l'IA génère des expressions), et **double gain perf**
  ([P1/P2](03-performance.md)).
- **Sortie** : expressions riches utilisables dans filter/if_else/switch/map, AST réutilisé par ligne.

> **Porte de sortie Phase 0** : IA appelable + évaluée · lignage & snapshots persistés · métriques
> par nœud · expressions AST. On peut alors attaquer A sans dette.

---

## Phase 1 — Pari A : l'intention d'abord *(≈ 3-4 mois)*

Objectif : l'utilisateur **décrit**, la plateforme **construit** ; le canevas devient la couche de
confiance. Livré en marches successives (valeur dès A1).

### A1 — Génération d'expression par prompt *(la plus petite marche, forte valeur)*
- **Existe** : F4 (AST + fonctions), catalogue de nœuds.
- **À construire** : « garde les commandes > 100 € du mois dernier » → condition valide générée,
  montrée, éditable. Validée par parsing (pas d'exécution de texte libre).
- **Sortie** : dans tout champ condition/expression, un bouton « décrire » produit l'expression.

### A2 — Assistant de configuration de nœud
- **Existe** : `catalog.ts` (schéma structuré des nœuds/champs), introspection (schémas de connexion).
- **À construire** : décrire une étape en langage naturel → l'IA **choisit le type de nœud et
  remplit ses champs** (le catalogue sert de « schéma d'outils » au modèle). L'utilisateur valide.
- **Sortie** : « ajoute une étape qui déduplique par email » crée et configure le nœud.

### A3 — Génération de pipeline complet depuis une description
- **Existe** : `TemplateGraph` **sérialisable, versionné, hashé** (`rete.ts`, `templates.rs`) — un
  graphe est déjà un artefact **générable par machine** ; versions immuables pour tracer.
- **À construire** : une description multi-étapes → **graphe complet** (nœuds + arêtes + connexion +
  planification + alerte) proposé comme **brouillon**. Génération contrainte au catalogue réel
  (pas de nœud inexistant) + vérification d'acyclicité (déjà dans `template.rs`).
- **Sortie** : un flux de bout en bout produit depuis une phrase, ouvert dans l'éditeur en brouillon.

### A4 — Le canevas comme couche de confiance
- **Existe** : éditeur mûr (undo/redo, exécution nœud-par-nœud, debug, diff de version à créer),
  introspection pour le mapping.
- **À construire** : **explication en langage clair** de ce que fait le pipeline généré ;
  **mapping de schéma automatique** source→destination (cf. [doc 06 §2.2](06-fonctionnalites-evolution.md)) ;
  **validation avant publication** (dry-run sur échantillon via l'exécution partielle existante) ;
  distinction **brouillon vs version publiée** (corrige la pollution d'historique notée en [02](02-fonctionnalite-ux.md)).
- **Sortie** : l'utilisateur *comprend et valide en dix secondes* ce que l'IA a construit.

> **Porte de sortie Phase 1** : un nouvel utilisateur obtient un pipeline fonctionnel **sans dessiner
> de nœud**, et peut tout auditer/ajuster sur le canevas. Mesure : temps « idée → pipeline qui tourne ».

---

## Phase 2 — Pari B : pipelines auto-réparants *(≈ 3-5 mois)*

Objectif : l'intégration reste fiable **sans surveillance humaine**. Dépend de A (structure comprise)
et des fondations F2/F3.

### B1 — Détection de dérive de schéma
- **Existe** : introspection + snapshots (F2).
- **À construire** : comparer le schéma courant d'une source au **dernier snapshot** ; détecter
  colonne renommée/supprimée/type changé ; **signaler** avant que le run ne casse en silence.
- **Sortie** : alerte « la colonne `client_id` a disparu de la source X, 3 pipelines impactés ».

### B2 — Robustesse d'exécution (socle du self-healing)
- **Existe** : checkpoints/reprise (`resume`), gestion d'erreur par nœud (stop/continue + retry),
  notifications.
- **À construire** : **sortie d'erreur routable** + file de rejets (cf. [doc 06 §1.5](06-fonctionnalites-evolution.md)) ;
  **backoff exponentiel** ; **rejeu fidèle** — corriger la limite où `resume` ne rejoue pas les
  variables surchargées (`executions.rs:283`).
- **Sortie** : un run peut isoler les lignes fautives, réessayer intelligemment, être rejoué à l'identique.

### B3 — Agent de supervision (le cœur de B)
- **Existe** : F1 (IA), F2 (lignage), F3 (observabilité), audit.
- **À construire** : sur échec/dérive, un agent **diagnostique** (corrèle logs + lignage + snapshot),
  **propose un correctif** (remapper une colonne, ajuster un type, régénérer une étape via A2),
  et l'**applique sur validation** (ou en auto pour les cas sûrs, tracé à l'audit). Toujours
  **expliqué** en langage clair.
- **Garde-fous** : proposition par défaut, application auto seulement sur classes de correctifs
  sûres et réversibles ; tout est versionné (rollback existant) et audité.
- **Sortie** : « la source a renommé `email`→`mail` ; j'ai remis à jour le mapping, run relancé, OK. »

### B4 — Alerting & supervision proactive
- **Existe** : `notifier.rs` (in_app/email/webhook HMAC), connecteurs Teams/Discord/Telegram.
- **À construire** : **alertes sur seuils** (taux d'échec, dépassement de durée/SLA, 0 ligne),
  **résumé périodique**, **relance-depuis-l'échec en un clic**, canaux Teams/Discord réutilisés.
- **Sortie** : l'utilisateur est prévenu *utilement* et agit en un clic — ou n'a rien à faire (B3).

> **Porte de sortie Phase 2** : un pipeline survit à une dérive de schéma courante **sans
> intervention**, avec explication. Mesure : % de pannes auto-résolues, temps moyen de rétablissement.

---

## Phase 3 — Pari D : souveraineté / local-first *(≈ 3-4 mois, + track streaming)*

Objectif : **tout ce qui précède, chez le client, sous son contrôle, la donnée ne sort jamais.**
Capitalise A et B ; consomme les correctifs sécurité.

### D1 — Fournisseur IA souverain (le swap rendu trivial par F1)
- **Existe** : F1 (abstraction + évals).
- **À construire** : implémentation d'un **modèle local/on-prem** derrière `LlmProvider` (ou API
  privée maîtrisée), passant le **même harnais d'évals** que Claude ; mode « IA locale » activable
  par config. A et B fonctionnent alors **hors ligne**.
- **Sortie** : intention + auto-réparation opérationnelles sans appel cloud.

### D2 — Durcissement « prêt pour l'on-prem » (gating sécurité)
- **Existe** : constats prêts à corriger dans [01](01-securite.md)/[05](05-securite-approfondie.md).
- **À construire (bloquant)** : fail-fast `JWT_SECRET`/`ENCRYPTION_KEY` ([SA1](05-securite-approfondie.md#sa1)),
  **auth du canal gRPC moteur** ([SC1](05-securite-approfondie.md#sc1)), conteneurs **non-root** +
  `no-new-privileges` ([SC6](05-securite-approfondie.md#sc6)), **CSP Tauri** ([SC7](05-securite-approfondie.md#sc7)),
  **coffre à secrets** remplaçant `{{env.*}}` ([S11](01-securite.md)), cloisonnement du volume
  `DATA_DIR` ([SC5](05-securite-approfondie.md#sc5)).
- **Sortie** : une instance déployable en environnement sensible sans réserve de sécurité majeure.

### D3 — Exécution souveraine desktop/edge (Tauri)
- **Existe** : app **Tauri** (`src-tauri/`), moteur **Rust/WASM autonome**, capacités Tauri minimales.
- **À construire** : **moteur embarqué** dans le desktop (exécution 100 % locale), mode connecté
  optionnel ; profils « poste », « on-prem », « edge ».
- **Sortie** : un binaire qui intègre les données d'un poste/site **sans aucun cloud**.

### D4 — Packaging & positionnement « reste chez vous »
- **Existe** : **branding/marque blanche** en base (migration `branding`), multi-tenant, RBAC.
- **À construire** : mode **air-gapped**, **résidence des données** documentée, offre **white-label**
  embarquable, guide de conformité (RGPD). C'est l'argument commercial du wedge souverain.
- **Sortie** : une offre « intégration de données souveraine » packagée et démontrable.

> **Porte de sortie Phase 3** : démonstration de bout en bout — *« je décris mon intégration en
> français, elle se construit, tourne, se répare, et rien n'a quitté mon infrastructure »*.

---

## Chantier parallèle — Moteur en streaming *(à lancer tôt, livrer avant D à l'échelle)*
- **Existe** : orchestrateur DAG, mais `Batch = Vec<Value>` **tout en mémoire** ([perf](03-performance.md)).
- **À construire** : traitement **par flux/chunks** ligne-à-ligne, plafonds mémoire par exécution.
- **Bloquant pour** : gros volumes on-prem (D3/D4). Non bloquant pour A/B sur volumes modérés.

---

## Récapitulatif — jalons, dépendances, existant vs à construire

| Jalon | Dépend de | Existe déjà | À construire | Sortie / mesure |
|---|---|---|---|---|
| F1 Abstraction IA + évals | — | — | interface + Claude + évals | IA testée, fournisseur swappable |
| F2 Lignage & snapshots | — | introspection, previews, logs | persistance lignage/catalogue | lignage par run |
| F3 Observabilité | — | logs, stats, métriques run | métriques **par nœud** | durée/volume/erreur par nœud |
| F4 Expressions AST | — | `expr.rs` | AST + fonctions | expressions riches (+ perf) |
| A1 Expr par prompt | F1,F4 | catalogue | génération contrainte | bouton « décrire » |
| A2 Config de nœud par IA | F1 | catalogue, introspection | nœud choisi+rempli | étape en langage naturel |
| A3 Pipeline par description | F1,A2 | graphe JSON versionné/hashé | génération de graphe | flux depuis une phrase |
| A4 Canevas de confiance | A3,F2 | éditeur, exéc. partielle | explication, mapping auto, brouillon/publié | audit en 10 s |
| B1 Dérive de schéma | F2 | snapshots | comparateur | alerte de dérive |
| B2 Robustesse d'exécution | — | checkpoints, retry | sortie d'erreur, rejeu fidèle | lignes isolées, rejeu identique |
| B3 Agent de supervision | F1,F2,F3,B1,B2,A2 | audit | diagnostic→correctif→apply | % pannes auto-résolues |
| B4 Alerting proactif | F3 | notifier, Teams/Discord | seuils/SLA, relance 1-clic | alerte utile / action 1-clic |
| D1 IA souveraine | F1 | — | provider local + évals | A/B hors ligne |
| D2 Durcissement on-prem | (sécurité) | constats 01/05 | fixes bloquants | instance sans réserve majeure |
| D3 Exécution desktop/edge | D1,D2 | Tauri, moteur Rust/WASM | moteur embarqué | intégration 100 % locale |
| D4 Packaging souverain | D3 | branding, RBAC | air-gapped, white-label | offre démontrable |
| // Streaming moteur | — | orchestrateur DAG | flux/chunks | gros volumes on-prem |

---

## Risques & points de vigilance

- **IA non déterministe dans un outil de données** : cantonner l'IA à **construire et superviser**
  (A/B), pas à traiter chaque ligne par défaut ; toute sortie IA est **validée** (parsing, schéma,
  dry-run) avant exécution. Évals obligatoires (F1) pour éviter les régressions silencieuses.
- **Auto-réparation trop agressive** : application auto limitée aux correctifs **sûrs et
  réversibles**, tout versionné + audité, rollback à un clic.
- **Coût/latence IA** : budgets et cache (F1) ; D1 apporte l'option locale.
- **Sécurité = prérequis, pas option, pour D** : D2 est **bloquant** ; ne pas vendre « souverain »
  tant que les points Critique/Élevés de [05](05-securite-approfondie.md) ne sont pas traités.
- **Ne pas retarder le streaming** : plus le code natif « tout-en-mémoire » s'étend, plus la bascule
  coûte — lancer le track tôt.

---

## Séquence courte (si on ne devait retenir qu'une ligne par phase)

1. **Phase 0** — rendre l'IA appelable/évaluée, capturer le lignage, mesurer par nœud, enrichir les expressions.
2. **Phase 1 (A)** — de « décrire une condition » à « décrire tout un pipeline », le canevas devenant la couche de confiance.
3. **Phase 2 (B)** — détecter la dérive, isoler/rejouer, puis un agent qui diagnostique, corrige et explique.
4. **Phase 3 (D)** — swap IA local, durcissement on-prem, moteur embarqué Tauri, offre « reste chez vous ».

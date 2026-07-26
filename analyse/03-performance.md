# Performance

> Classé par impact décroissant. Beaucoup de ces points ne mordent que **sur gros
> volumes / exécutions fréquentes** — à prioriser selon l'usage réel.

## Ce qui est déjà bien

- **Cache des modules WASM compilés** : la compilation Wasmtime (coûteuse) est faite une seule fois via `OnceLock` pour les runtimes JS/Python, et un cache invalidé au `mtime` pour les plugins ([scripts.rs:34](../integrateur-engine/src/scripts.rs#L34), [plugins.rs:28](../integrateur-engine/src/plugins.rs#L28)). Seule l'instanciation est refaite par exécution (nécessaire à l'isolation). Très bon choix.
- **gRPC en streaming** pour `ExecutePipeline` : les événements sont poussés au fil de l'eau plutôt qu'en un bloc ([grpc.rs:106](../integrateur-engine/src/grpc.rs#L106)).
- **Pagination** côté API et front (`per_page`, [studio/+page.svelte:32](../integrateur-frontend/src/routes/studio/+page.svelte#L32)).
- **Scripts sortis du runtime async** via `spawn_blocking` (pas de blocage de l'exécuteur tokio, [scripts.rs:131](../integrateur-engine/src/scripts.rs#L131)).

## P1 — Reconstruction de clients/pools à chaque exécution {#p1}
**Impact : Moyen (élevé si exécutions fréquentes)**

- Chaque nœud SQL **crée puis ferme un pool** : SQLite (`max_connections(1)`), MySQL (`max_connections(2)`) ([sql.rs:74](../integrateur-engine/src/connectors/sql.rs#L74), [sql.rs:133](../integrateur-engine/src/connectors/sql.rs#L133)). PostgreSQL ouvre une connexion neuve par exécution ([connectors.rs:648](../integrateur-engine/src/connectors.rs#L648)).
- Les connecteurs REST reconstruisent un `reqwest::Client` **à chaque appel**, y compris **dans les boucles de pagination** (un client neuf par page pour Airtable/Baserow) ([rest.rs:15](../integrateur-engine/src/connectors/rest.rs#L15), [rest.rs:164](../integrateur-engine/src/connectors/rest.rs#L164)).

`reqwest::Client` est conçu pour être **réutilisé** (pool de connexions, cache TLS,
résolution DNS) ; en recréer un par requête annule ces gains et refait le handshake
TLS à chaque fois.

**Recommandation** :
- Un `reqwest::Client` partagé (statique/`OnceLock`) réutilisé par tous les nœuds HTTP ; au minimum, un seul client par exécution de connecteur (hors de la boucle de pagination).
- Pool BDD réutilisable entre exécutions (cache par empreinte de connexion), avec `min_connections` et durée de vie bornée — attention à ne pas garder des credentials/pools trop longtemps.

## P2 — `.await` séquentiels potentiellement parallélisables {#p2}
**Impact : Moyen** — _à confirmer par profilage_

Plusieurs handlers enchaînent des requêtes indépendantes (ex. RBAC `ws_role` fait
deux `SELECT` successifs — explicite et implicite via org — [rbac.rs:107](../integrateur-api/src/rbac.rs#L107)).
Ces cas peuvent être fusionnés en une requête SQL, ou lancés en parallèle avec
`tokio::join!` quand ils sont indépendants.

**Recommandation** : repérer les séquences `await … await` sans dépendance de
données dans `handlers/*` et `repository.rs` ; fusionner en une requête (JOIN /
CTE) ou paralléliser. Petit gain unitaire mais fréquent.

## P3 — Traitement 100 % en mémoire (pas de streaming) {#p3}
**Impact : Moyen à Élevé sur gros datasets**

Le type de travail est `Batch = Vec<Value>` **entièrement matérialisé** :

- `file_read` lit tout le fichier en mémoire puis parse ([connectors.rs:66](../integrateur-engine/src/connectors.rs#L66)).
- `pg_read` matérialise toutes les lignes (`row_to_json` sur `query`, pas `query_raw`/curseur) ([connectors.rs:692](../integrateur-engine/src/connectors.rs#L692)).
- Les connecteurs REST accumulent toutes les pages dans un `Vec` avant de rendre.

**Scénario** : un pipeline sur un fichier / une table de plusieurs Go fait exploser
la RAM du moteur (aggravé par la limite mémoire par exécution). Pour un *intégrateur
de données*, c'est la limite structurante.

**Recommandation** : introduire un mode **streaming/chunké** entre nœuds (itérateurs
de lots), au moins pour les connecteurs source→destination linéaires (fichier→BDD,
BDD→fichier). Curseurs SQL (`fetch` par lot), lecture CSV/JSONL ligne à ligne,
écriture incrémentale. C'est un chantier, mais c'est celui qui débloque le passage
à l'échelle.

## P4 — Copies de gros vecteurs (`clone`) {#p4}
**Impact : Moyen sur gros volumes**

Les connecteurs renvoient souvent `single(rows.clone())` / `Value::Array(rows.clone())`
tout en gardant `rows` pour le chaînage (ex. [rest.rs:246](../integrateur-engine/src/connectors/rest.rs#L246), écritures SQL).
Sur des lots volumineux, ces clones dupliquent tout le dataset en mémoire.

**Recommandation** : préférer le passage par référence / `Arc<[Value]>` pour les
données qui « traversent » un nœud sans modification, ou déplacer (`std::mem::take`)
plutôt que cloner quand la sortie = l'entrée.

## P5 — `file_write` en mode `append` : lecture-réécriture complète {#p5}
**Impact : Faible/Moyen (dégénère en O(n²))**

En `append`, le fichier existant est **entièrement relu en mémoire, concaténé, puis
réécrit** ([connectors.rs:230](../integrateur-engine/src/connectors.rs#L230)). Des
appends répétés (déclencheur fréquent) recopient tout à chaque fois.

**Recommandation** : ouvrir en `OpenOptions::append(true)` et écrire uniquement le
delta (CSV/JSONL s'y prêtent bien).

## P6 — Frontend : bundle & rendu de l'éditeur {#p6}
**Impact : à évaluer** — _non profilé_

- Vérifier le **code-splitting** par route (SvelteKit le fait par défaut ; s'assurer que l'éditeur de nœuds `rete`/canvas n'est pas dans le bundle initial).
- **Virtualiser** les longues listes (exécutions, audit, logs) si elles ne le sont pas.
- **Debounce** sur les recherches et les sauvegardes auto ; éviter les rechargements complets (`loadProjects`/`loadTemplates` déclenchés par `$effect`, [studio/+page.svelte:50](../integrateur-frontend/src/routes/studio/+page.svelte#L50)) quand un rafraîchissement ciblé suffirait.

## P7 — Pool PostgreSQL de l'API {#p7}
**Impact : Faible** — dimensionnement

`DB_MAX_CONNECTIONS` par défaut à 10 ([config.rs:29](../integrateur-api/src/config.rs#L29)).
Correct pour démarrer ; à ajuster selon la charge et le nombre d'instances, et à
documenter (min connections, timeouts d'acquisition).

---

# Compléments — revue approfondie multi-agents (2026-07-20)

## P8 — Expression & regex re-parsées à chaque ligne (moteur)
**Impact : Élevé sur gros batches**

Les conditions/expressions de nœuds (`transform/filter`, `map` op set/expr,
`control/if_else`, `switch`) sont **tokenisées et parsées à chaque ligne**
([expr.rs:24](../integrateur-engine/src/expr.rs#L24)) ; pire, la regex de l'opérateur
`~=` est **recompilée à chaque ligne** ([expr.rs:266](../integrateur-engine/src/expr.rs#L266)).
Pour N lignes, N compilations inutiles.

**Recommandation** : parser l'expression **une seule fois** en AST réutilisable et
compiler les regex à ce moment-là ; évaluer l'AST par ligne.

## P9 — Clones profonds de batches sur les arêtes (moteur)
**Impact : Élevé**

`main_input` clone toute l'entrée pour presque chaque nœud
([nodes.rs:235](../integrateur-engine/src/nodes.rs#L235)) ; le routage clone le batch
**par arête sortante** ([orchestrator.rs:339](../integrateur-engine/src/orchestrator.rs#L339)) ;
`map` reconstruit `Value::Object(obj.clone())` **par ligne** ([transform.rs:63](../integrateur-engine/src/transform.rs#L63)).
Coût en `O(données × arité)` — probablement le premier poste d'allocations.

**Recommandation** : passer les batches par `Arc`/déplacement, éviter le clone sur
les arêtes à consommateur unique, ne cloner l'objet dans `map` que si l'op le nécessite.
(Recoupe [P4](#p4) de l'audit initial.)

## P10 — Checkpoint : sérialisation de tout l'état après chaque nœud
**Impact : Moyen/Élevé (quadratique cumulé)**

Quand les checkpoints sont activés, chaque nœud réussi **clone l'état complet**
(`pending_inputs`, données réelles en attente) puis le **sérialise en JSON sur disque**
([orchestrator.rs:356](../integrateur-engine/src/orchestrator.rs#L356), [checkpoint.rs:47](../integrateur-engine/src/checkpoint.rs#L47)).

**Recommandation** : checkpoint incrémental/différentiel, throttling (tous les N nœuds
ou X secondes), format binaire compressé plutôt que JSON.

## P11 — `bytes_processed` sérialise toutes les données par nœud
**Impact : Moyen**

`v.to_string().len()` est calculé sur **chaque ligne de chaque sortie** juste pour la
métrique d'octets ([orchestrator.rs:295](../integrateur-engine/src/orchestrator.rs#L295)).

**Recommandation** : estimer la taille sans sérialiser (ou échantillonner), ou rendre
la métrique optionnelle.

## P12 — Jointure quadratique (moteur)
**Impact : Moyen**

`transform::join` refait un `right.iter().position(std::ptr::eq)` pour chaque
appariement ([transform.rs:136](../integrateur-engine/src/transform.rs#L136)) →
jusqu'à `O(left × matches × right)`.

**Recommandation** : indexer `right` par clé (`HashMap<String, Vec<usize>>`) et marquer
`matched_right[idx]` directement.

## P13 — Clients HTTP recréés + N+1 (connecteurs Google/Microsoft)
**Impact : Élevé** (aggravation de [P1](#p1))

`http()` reconstruit un `reqwest::Client` à chaque requête
([google.rs:23](../integrateur-engine/src/connectors/google.rs#L23), microsoft.rs:23) ;
pire, Gmail read et `gmail_poll` créent **un client par message** dans une boucle
séquentielle ([google.rs:272](../integrateur-engine/src/connectors/google.rs#L272),
[watch.rs:325](../integrateur-engine/src/connectors/watch.rs#L325)).

**Recommandation** : `reqwest::Client` partagé (statique) ; paralléliser les fetchs
par message (`buffer_unordered`).

## P14 — Pas de pooling persistant + matérialisation non bornée (connecteurs)
**Impact : Moyen**

Mongo (`with_uri_str`), Redis (`get_multiplexed_async_connection`) recréent le client
à chaque exécution ; Mongo `try_collect()` charge **tous** les documents sans `limit`
([mongo.rs:54](../integrateur-engine/src/connectors/mongo.rs#L54)) ; FTP/SFTP/Drive
lisent le fichier entier en mémoire.

**Recommandation** : cache de clients par `connection_id` ; `limit`/pagination Mongo ;
plafond de taille sur les téléchargements. (Recoupe [P3](#p3).)

## P15 — Lecture de logs API : fichier entier en mémoire
**Impact : Moyen**

`read_log_slice` fait `fs::read_to_string` du `.jsonl` complet puis `skip/take`
([executions.rs:409](../integrateur-api/src/handlers/executions.rs#L409)) — quel que
soit l'offset. Un log de plusieurs centaines de Mo sature la RAM à chaque appel.

**Recommandation** : lecture en flux (`BufReader::lines()` + `skip`/`take`).

## P16 — Rollups de stats sans dénormalisation workspace
**Impact : Moyen sur gros volumes**

`executions::list_workspace` et tous les `stats::*` reconstruisent un
`JOIN executions→templates→projects` filtré sur `workspace_id`, agrégé sur 90 jours,
à chaque appel. La table `executions` n'a pas de colonne `workspace_id` dénormalisée
(le code note lui-même la table matérialisée « à venir », [stats.rs:3](../integrateur-api/src/handlers/stats.rs#L3)).

**Recommandation** : table matérialisée `stats_executions` (rollup périodique) ou
colonne `workspace_id` + index dédié.

## P17 — Frontend : polling de logs non incrémental
**Impact : Moyen**

Pendant une exécution, l'éditeur recharge **chaque seconde** l'exécution +
`logs?limit=500` (rechargement complet) + la liste d'exécutions → ~3 req/s et 500
lignes réémises à chaque tick, alors que `LogsResponse` expose un champ `offset` inutilisé
([studio/t/[id]/+page.svelte:473](../integrateur-frontend/src/routes/studio/t/[id]/+page.svelte#L473)).

**Recommandation** : polling par `offset` (nouvelles lignes seulement), espacer le
rafraîchissement de la liste.

## P18 — Frontend : N+1 dans l'historique d'un nœud
**Impact : Faible (à la demande)**

`NodeProperties` charge le contenu de chaque version dans une boucle `await`
séquentielle (jusqu'à 11 requêtes en série, [NodeProperties.svelte:149](../integrateur-frontend/src/lib/components/NodeProperties.svelte#L149)).

**Recommandation** : `Promise.all` ou endpoint « historique d'un nœud ».

**Confirmé bon côté front** : code-splitting par route correct (rete + CodeMirror
uniquement sur la route éditeur), pagination partout (exécutions 25, audit 30, logs 500),
débounces bien réglés. Virtualisation non nécessaire aux volumes actuels.

# Plan de tests exhaustif — Moteur (`integrateur-engine`)

> Catalogue de cas de test pour l'intégration continue, **ancré sur le code réel**.
> Complète la [stratégie de tests](10-strategie-de-tests.md). Voir aussi
> [API](11-plan-tests-api.md) et [frontend](13-plan-tests-frontend.md).

## Conventions & outillage (à créer — rien n'existe aujourd'hui)

Tags : **[U]** unitaire · **[P]** property (`proptest`) · **[M]** métamorphique · **[F]** fuzz (`cargo-fuzz`) · **[TC]** round-trip via testcontainers · **[HTTP]** mock HTTP (`wiremock`) · **[SANDBOX]** évasion/limites WASM · **[SEC]** sécurité/non-régression · **[NEG]** négatif.

Prérequis : ajouter `proptest` en `[dev-dependencies]`, créer un crate `fuzz/` (cargo-fuzz + `libfuzzer-sys` + `arbitrary`), un dossier `tests/` d'intégration orchestrateur. Remplacer le **gating par variables d'env** (`TEST_PG_URL`, `TEST_MYSQL_URL`, …) par des **testcontainers** démarrés dans le job. Compiler `guests/{js,py,plugin-example}` en `wasm32-wasip1` **avant** `cargo test` (sinon les tests script/plugin se sautent silencieusement).

⚠️ **Piège Windows/Linux** : les cas `"C:\\..."` ne sont absolus que sous Windows ; sous Linux ils passent comme chemins relatifs. Rendre les tests de path traversal déterministes (assert sur le message « hors du répertoire », pas juste `is_err`).

---

# Partie A — Cœur d'exécution & transformations

## `nodes.rs`
- **[U]** `execute` : table de routage de chaque `node_type` ; type inconnu → err (existant) ; préfixe `plugin/` → `run_plugin` ; `dry_run` + connecteur write → sortie=entrée sans effet de bord (existant), à étendre à tous les SGBD ; `dry_run` sur non-écrivain → exécution normale. **[P]** `dry_run` n'altère pas la sortie d'un non-écrivain.
- **[U]** `is_write_connector` : `file_write`→true ; `postgresql` + `operation=write`→true, read/absent→false ; transform/parser→false ; connecteur inconnu + write→true (préfixe décide).
- **[U/M/P]** `write_mapping`/`apply_write_mapping` : `operation≠write` ou mapping vide → None ; `from=field` (absent→Null) ; `from=const` (absent→Null) ; `from` inconnu→err ; `column` absent/vide→err ; ligne non-objet→Null (pas de panic) ; mapping identité = round-trip ; `|out|==|rows|`.
- **[U/P]** `main_input` : concatène tous les ports ; aucun port→vide ; `len==Σ len(port)`.
- **[U/F]** `inline_input` : tableau émis ; **chaîne** JSON de tableau parsée ; chaîne non-tableau/non-JSON→err ; absent/autre type→err ; `[]`→0 ligne ; fuzz chaîne arbitraire→jamais de panic.
- **[U]** `input/upstream` : émet `env.upstream_input` ; vide→0 ligne.
- **[U/M]** `sub_pipeline` (`pipeline/call`) : `template_id` absent→err ; non résolu→err ; JSON invalide→err ; nominal (existant) ; **garde profondeur** `depth>=5`→err ; cascade jusqu'à MAX_DEPTH=5 puis 6ᵉ échoue sans stack overflow ; `pipeline/call(passthrough) ≡ passthrough`.
- **[U/P]** `if_else` : condition absente→err ; route true/false (existant) ; **toujours** 2 ports ; condition invalide→err propagé ; `len(true)+len(false)==len(entrée)` ; ports disjoints ; `if_else(cond)` vs `if_else(!cond)` → ports croisés.
- **[U/P]** `switch` : `cases` absent→err ; `condition` absente→err ; port défaut `case_{i}` ; **premier** match (existant) ; aucun→`default` ; `default` toujours présent ; deux cas même port→fusion ; `cases=[]`→tout en default ; Σ ports==entrée ; chaque ligne dans exactement un port.
- **[U/P]** `wait` : `duration_ms` absent→err ; passe inchangé ; >5 min → **borné à 300 000** ; `0`→pas d'attente ; sortie==entrée.
- **[U/P]** `foreach` : `path` absent→err ; explose un tableau (existant) ; chemin imbriqué ; Null/absent→ligne ignorée ; scalaire→1 élément ; tableau vide→0 ; ligne non-objet→ignorée ; `len(sortie)==Σ(len|0|1)`.

## `transform.rs`
- **[U/P/M]** `filter` : condition absente→err ; garde les vraies (existant) ; 0/toutes-fausses/toutes-vraies ; condition invalide→err ; ligne non-objet→exclue sans panic ; `len(out)≤len(in)`, `out⊆in` ordre préservé ; `filter("true")`=id, `filter("false")`=∅ ; `filter(a&&b)==filter(a)∘filter(b)` ; `filter(a)⊎filter(!a)==in`.
- **[U/P/M]** `map` (rename/set/drop/keep) : `operations` absent→err ; pipeline complet (existant) ; rename (from/to manquant→err, from absent→no-op) ; set (value littéral | expr | ni l'un ni l'autre→err ; expr invalide→err ; écrase) ; drop (field manquant→err ; absent→no-op) ; keep (fields manquant→err ; garde seulement listés) ; op inconnu→err ; ligne scalaire→`{value:…}` ; `operations=[]`=id ; ordre significatif (`set x` puis `drop x`) ; `|map|==|in|` ; `keep(K)`→clés⊆K ; `drop(f)`→f absent ; **rename réversible** ; `rename(a→b)≡set(b,row.a)+drop(a)` ; `keep(toutes clés)`=id.
- **[U/P/M]** `join` : union (concat left+right) ; inner/left/outer (existant) ; `left_key` absent→err ; `right_key` défaut=left_key ; **la gauche gagne** en collision ; clé absente→non appariée ; clés dupliquées→produit cartésien ; port absent→vide ; `left=[]` ; coercition `120`(num) vs `"120"`(str) matchent ; **incohérence** `1` vs `1.0` ne matchent pas (finding) ; `inner⊆left⊆outer` ; union `len=l+r` ; inner symétrique (swap) ; **[F/perf]** gros lot clé dupliquée → coût O(n·m) borné.
- **[U/P/M]** `aggregate` : `aggregations` absent→err ; count/sum/avg/min/max + group_by (existant) ; avg/min/max sans nombre→Null ; op inconnu→err ; nom sortie (`as`|`op_field`|`op`) ; **group_by vide**→1 groupe clé "" ; déterministe (BTreeMap) ; multi-champs ; champ absent→clé partielle ; `count==|groupe|` ; Σcount==len(in) ; `min≤avg≤max` ; `sum==avg×count` ; nb groupes==combinaisons distinctes ; insensible à l'ordre d'entrée.
- **[U/P/M]** `sort` : `by` absent/vide→err ; multi-champs asc+desc (existant) ; défaut asc ; coercition `"120"` numérique ; champ absent (None) trié avant ; types mixtes→repli chaîne ; 0/1 ligne inchangé ; permutation ; ordonné ; **idempotent** ; **stable** ; `sort(desc)==reverse(sort(asc))` hors ex æquo ; indépendant de l'ordre initial.
- **[U/P/M]** `deduplicate` : `keys` absent/vide→err ; first (existant) ; last (garde position du first) ; clés composites ; champ absent→clé "" ; 0/1 ligne ; coercition (1 vs 1.0 ne dédupliquent pas) ; `len(out)≤len(in)` ; clés uniques en sortie ; **idempotent** ; first⊆in ordre préservé.
- **[U]** helpers `compare_values` (None<Some), `key_string`, `merge_rows` (non-objets→défaut).

## `expr.rs`
- **[U/F]** `tokenize` : chaque opérateur (`== != >= <= > < ~= && || ! ( )`) ; chaînes `'…'`/`"…"` (non terminée→err) ; nombres entiers/décimaux/négatifs ; identifiants `_`/`.` ; caractère inattendu→err ; nombre mal formé→err ; fuzz→jamais de panic.
- **[U]** `eval_value`/parser : comparaisons, logique+parenthèses (existants) ; précédence `|| < && < ! < comparaison` ; jeton résiduel→err ; parenthèse manquante→err ; opérande manquant→err ; `~=` match/no-match, **regex invalide→err**, motif non-chaîne→err, applique sur valeur convertie ; chemins imbriqués ; identifiant/chemin inconnu→Null ; racine≠row→Null ; littéraux true/false/null ; coercition `"120"==120`, `36==36.0` ; comparaison de chaînes lexicographique ; incomparable→false.
- **[U/P]** `truthy` : bool/null/0/""/[]/{}  ; `eval(e)==truthy(eval_value(e))`.
- 🔴 **[U/F][SEC] finding récursion** : expression `"((((…))))"` très profonde ou `!!!!…!row.x` → **doit renvoyer Err borné sans stack overflow** (rouge tant que la borne de profondeur n'existe pas) ; fuzz `eval` → pas de panic/hang/SO.
- **[P/M]** De Morgan `!(a||b)==!a && !b` ; `eval("!(e)")==!eval("e")` ; `a&&b` ; commutativité `==`/`!=`.

## `vars.rs`
- **[U]** `VarContext::build` : defaults + overrides (existant) ; `sys` (execution_id, current_date 10 car., current_timestamp ISO) ; default non-string stringifié ; `civil_from_days` (dates connues).
- **[U/P/M]** `substitute`/`substitute_str`/`lookup` : `{{var}}`/`{{env}}`/`{{sys}}` résolus ; récursif objets/tableaux ; plusieurs placeholders + texte ; `{{ var.x }}` trim ; `{{var.inconnue}}`→err ; préfixe non reconnu→err ; non fermé→err ; `{{env.ABSENTE}}`→err ; `{{sys.inconnu}}`→err ; valeurs non-chaîne inchangées ; **pas de ré-expansion** (une valeur contenant `{{…}}` n'est pas re-substituée) ; substitution sans placeholder=id ; structure préservée.
- 🔴 **[U][SEC] finding fuite env** : `{{env.PATH}}`/secret arbitraire actuellement lu sans allowlist → non-régression : une clé hors-liste doit échouer une fois l'allowlist en place.

## `template.rs`
- **[U/F]** `parse`/`validate` : minimal valide (existant) ; `nodes` vide→err ; id dupliqué→err ; edge vers nœud inexistant→err ; edge boucle→err ; JSON malformé→err ; ports défaut (existant) ; `error_handling` défaut (Stop, 1000 ms, 0) ; `on_error` lowercase ; fuzz `parse`→pas de panic (vérifier que les `.expect("validé")` aval tiennent).
- **[U/P]** `check_acyclic` (Kahn) : DAG linéaire/diamant OK ; cycle simple/long→err ; property : graphe accepté ⇒ ordre topo, arête arrière ⇒ toujours rejeté.
- **[U/P/M]** `prune_to` : garde ancêtres+cible (existant) ; cible inconnue→err ; racine→cible seule ; edges hors sous-graphe retirés ; sous-graphe acyclique, edges dans `keep`. `solo_with_input` : `__dataset__→cible` (existant) ; config cible conservée ; cible inconnue→err ; `rows=[]`→graphe valide.
- **[note]** aucune fonction `hash` dans `template.rs` (le hash SHA-256 est côté API `save_version`) — si ajoutée : déterminisme + sensibilité aux changements.

## `orchestrator.rs`
- **[U]** `run`/`run_graph` : linéaire→Completed + stats (existant) ; **branches parallèles** (existant) ; ordre déterministe (`ready.sort()`) ; diamant (d exécuté une fois après b,c) ; variable inconnue→échec propre (existant) ; multi-entrées concaténées ; multi-sorties routées ; port inexistant→batch vide sans panic ; DataPreview par nœud plafonné 20 lignes/64 Ko (existant partiel) ; capture entrée `target_node_id` (existant) ; colonnes ordre 1ʳᵉ apparition.
- **[U/P]** sémaphore : `max_parallel_branches=1`→sérialisé ; `=0`→borné à 1 ; à tout instant nb en cours ≤ max (compteur atomique).
- **[U]** erreurs par nœud : `on_error=stop`→PipelineFailed + failed_node_id (existant) ; `continue`→poursuit, NodeFailed, sorties vides (existant) ; `retry_count=N`→succès après k échecs ; épuisé→échec + logs « tentative i/N » ; `retry_delay_ms` respecté ; nœud aval avec deps échouées reçoit batch vide.
- **[U]** annulation : avant démarrage / pendant / pendant `wait` (select sur cancel).
- **[U/SEC]** timeout : `wait`/nœud lent dépassant le budget→PipelineFailed « timeout » ; `=0`→borné 1 s ; **finding** nœud CPU-bound → le timeout fire mais la tâche coopérative continue (documenter) ; rapide < budget→Completed.
- **[U/M]** checkpoints : 1 CheckpointSaved/nœud, supprimé au succès (existant) ; reprise saute les terminés (existant) ; sans checkpoint→exécution complète (existant) ; filtre nœuds absents du template courant ; échec d'écriture→continue ; reprise = même résultat qu'exécution complète.
- **[U]** `run_subgraph` : concat des terminaux ; plusieurs terminaux ; nœud non atteignable→break ; `input/upstream` reçoit env.
- **[U/P]** `preview_of`/`data_preview`/`input_capture` : outputs vide→None ; plafonds lignes/octets (garde 1ʳᵉ ligne) ; ports triés ; lignes scalaires→pas de colonnes.

## `checkpoint.rs`
- **[U/P/F]** `path_for` : alphanumérique+`-` conservé ; **traversée** `../../evil`→neutralisé (existant) ; caractères Windows dangereux neutralisés ; toujours sous `checkpoints/` ; property : tout id → reste sous `checkpoints/` ; fuzz → pas d'évasion ni panic.
- **[U/P/M/F]** `save`/`load`/`delete` : round-trip (existant) ; **écriture atomique** (`.tmp`+rename) ; absent→None (existant) ; **corrompu**→None + warning (existant) ; schéma incompatible→None ; delete absent→no-op ; crée le répertoire ; `load∘save=id` (proptest) ; fuzz `load` octets arbitraires→Some bien formé ou None.

## `debug.rs`
- **[U]** `debug_run` : démarrage en pause (existant) ; Step (existant) ; Continue jusqu'au breakpoint (existant) ; sans breakpoint→Completed ; Stop→PipelineFailed ; canal fermé→Stop ; breakpoint ciblé (amont exécuté) ; `watch_vars` vide→toutes, sinon filtrées, nom inexistant→absent ; substitution échoue→NodeFailed ; exécution échoue→fail ; `preview_map` plafond 50 ; parcours séquentiel déterministe ; DataAvailable input+output. **[P/M]** Σ rows_out==rows_processed ; debug (Continue immédiat) == séquence orchestrateur séquentiel.

## `parsers.rs`
- **[U/M/F]** `json_node` : parse (tableau explosé) (existant) ; objet→1 ligne ; champ absent/non-textuel→err ; JSON invalide→err ; stringify (existant) ; mode inconnu→err ; field défaut `raw` ; **parse∘stringify=id** ; fuzz raw arbitraire→pas de panic/OOM.
- **[U/M/P/F/SEC]** `csv_node`/`parse_csv`/`write_csv` : delimiter+headers (existant) ; sans headers→`col_0…` (existant) ; `flexible=true` ; champ absent→err ; delimiter multi-octets→1ᵉʳ ; stringify (union clés, Null→vide) ; non-string→to_string ; non-UTF8→err ; 0 ligne ; unicode round-trip ; **write∘parse=id** (existant) ; nb lignes==enregistrements ; 🔴 **injection CSV** (`=`,`+`,`-`,`@` en tête) actuellement écrite telle quelle → non-régression après neutralisation ; fuzz (guillemets non fermés, milliers de colonnes).
- **[U/F]** `xml_node`/`xml_to_json` : attributs `@`, répétés→tableau, vide→Null (existant) ; texte mixte→`#text` ; CDATA ; XML invalide→err (existant) ; vide→err ; 3+ répétés→tableau à 3 ; déclarations/PI ignorés ; fuzz (billion laughs/entités DTD — quick_xml ne résout pas par défaut ; imbrication profonde — pile explicite).
- **[U/F]** `html_node` : sélecteurs, attr, all (existant) ; `selectors` manquant→err ; selector manquant→err ; CSS invalide→err ; attr absent→Null ; texte trimmé ; fuzz document dégénéré.
- **[U/M/F]** `yaml_node` : parse/stringify (existant) ; invalide→err ; mode inconnu→err ; parse∘stringify (aux types près) ; fuzz **YAML alias bombs** (billion laughs).
- **[U/M/F]** `toml_node`/`toml_to_json` : tables imbriquées/types (existant) ; datetime→String ; tableaux→Array ; invalide→err ; parse∘stringify sous-ensemble ; fuzz octets arbitraires.

## Récapitulatif invariants (property) & cibles fuzz
| Fonction | Invariant |
|---|---|
| filter | `len(out)≤len(in)`, `out⊆in` |
| map | `len(out)==len(in)` |
| sort | permutation, ordonné, idempotent, stable |
| dedup | `len(out)≤len(in)`, clés uniques, idempotent |
| aggregate | `count==|groupe|`, `min≤avg≤max`, Σcount==len(in) |
| join | `inner⊆left⊆outer`, `union=l+r` |
| if_else/switch | partition disjointe et exhaustive |
| parsers | parse∘stringify=id (json/csv/yaml/toml) |
| checkpoint | `load∘save=id` ; chemin sous `checkpoints/` |
| expr | De Morgan, commutativité `==`, `eval=truthy∘eval_value` |

**Cibles cargo-fuzz** (propriété : ni panic/hang/OOM/SO) : `fuzz_expr`, `fuzz_csv`, `fuzz_xml`, `fuzz_html`, `fuzz_yaml`, `fuzz_toml`, `fuzz_json_inline`, `fuzz_template`, `fuzz_checkpoint_path`, `fuzz_checkpoint_load`.

---

# Partie B — Connecteurs, scripting, plugins, gRPC

## `connectors.rs` — fichiers, HTTP, PostgreSQL
- **[U]** Fichiers : round-trip JSON/CSV/JSONL/XLSX (existants) ; ODS/xls lecture ; CSV `;`+headers:false ; JSON objet unique ; JSONL lignes vides ; `append` (CSV/JSON/JSONL) ; append xlsx refusé ; format indéterminable→err ; JSON/JSONL malformé→err ; xlsx union clés/cellules vides.
- **[SEC]** **path traversal** `../`, `a/../../x`, absolu `/etc/passwd` refusés read **ET** write (existant partiel read — ajouter write + rendre le cas Windows déterministe).
- **[U]** `resolve_connection` : fusion config<credentials<nœud (existant) ; `connection_id` absent→err (existant) ; sans id→inchangé (existant).
- **[HTTP]** `http_request` : GET (tableau/objet/non-JSON→`{raw,status}`) ; POST/PUT/PATCH/DELETE body ; auth bearer/basic/api_key ; headers custom ; non-2xx→err (300 car.) ; `timeout_s` **plafonné 300** ; sans url / non-http / méthode non supportée→err (existant) ; auth inconnu / bearer sans token→err.
- 🔴 **[SEC]** SSRF : `http://169.254.169.254`, `127.0.0.1`, `[::1]`, IP privées 10./172.16./192.168. doivent être **bloquées** (rouge documentant l'absence de garde) ; redirection 302 vers IP privée bloquée.
- **[TC]** PostgreSQL : round-trip insert→upsert→read query/table+limit (existant gaté→testcontainer) ; **SELECT-only** enforced (DELETE/UPDATE/`WITH … DELETE`→refus) ; insert `jsonb_populate_recordset` ; upsert multi-clés `ON CONFLICT`/DO NOTHING ; procedure `CALL` par ligne + `proc_args` ; statement libre ; `table` invalide rejeté par `quote_ident` (existant) ; `sql_literal` échappe (existant) ; lot vide→no-op ; upsert sans conflict_key→err ; hôte injoignable→message serveur.
- 🔴 **[SEC]** Postgres `NoTls` (ligne 675) — connexion non chiffrée ; **mot de passe non URL-encodé** via `url:` casse le parsing (passer par champs séparés).

## `sql.rs` — SQLite & MySQL/MariaDB
- **[U]** SQLite : write insert→upsert→read (existant) ; sandbox `../`/absolu/`C:\` (existant — corriger Windows/Linux) ; `create_if_missing` ; upsert DO NOTHING ; mapping types (i64/f64/bool/String/NULL/exotique→NULL) ; ligne non-objet→err.
- **[TC]** MySQL/MariaDB : round-trip insert/upsert (`ON DUPLICATE KEY … VALUES()`) → read (existant incomplet→étoffer + testcontainer) ; SELECT-only ; `mysql_url` champs vs url ; upsert sans hors-clé→INSERT simple ; auth/base/table inexistante→err ; `acquire_timeout` 10 s.
- 🔴 **[SEC]** `mysql://user:password@…` (ligne 328) — TLS/plaintext + mot de passe non URL-encodé.

## `mssql.rs` — SQL Server (tiberius)
- **[TC]** round-trip insert (`@P1…`)→read (`SELECT TOP n`) ; SELECT-only ; identifiants `[nom]` via `quote_ident_mssql` ; **absence d'upsert** (mode:upsert fait un INSERT — limite connue) ; lignes non-objet→err ; lot vide→no-op ; mapping cellule ; auth/hôte→err.
- 🔴 **[SEC]** `cfg.trust_cert()` (ligne 34) accepte tout certificat auto-signé (MITM).

## `rest.rs` — GraphQL, no-code REST, messageries, OAuth
- **[HTTP]** GraphQL : POST `{query,variables}`→`data` aplati ; `errors`→err ; `flatten` (existant) ; auth token+headers ; **[SEC]** SSRF url arbitraire.
- **[HTTP]** Airtable : pagination `offset` (2 pages puis stop) ; `view` ; write lots de 10 ; `api_key`/`token` (absent→err) ; `urlencode` (existant) ; 401/429→err.
- **[HTTP/SEC]** Supabase : read `select` + apikey+bearer ; insert vs upsert (`merge-duplicates`) ; url/table/api_key requis ; SSRF url.
- **[HTTP]** Baserow : pagination `size=200`/`page++` ; write ligne par ligne ; url défaut `api.baserow.io` ; en-tête `Token` ; `next=null`/page vide stoppe.
- **[HTTP]** NocoDB : read v2 `list` (limit 1000) ; write Array ; en-tête `xc-token`.
- **[HTTP]** Snowflake : POST `/api/v2/statements` bearer OAUTH → colonnes `rowType`/data ; `account`→URL sinon `url` ; token/statement requis ; database/schema/warehouse/role optionnels ; non-2xx→err.
- **[HTTP]** Telegram : send `sendMessage` (config.text | champ text) ; read `getUpdates` ; token/chat_id requis ; `messages()`.
- **[HTTP]** Discord : send webhook vs bot (channel_id) ; read messages bot (limit 50) ; operation inconnue→err.
- **[HTTP]** Reddit : `/r/{sub}/{listing}` bearer+UA→`children[].data` ; token absent→err ; listing/limit défauts.
- **[HTTP/SEC]** `oauth_request` : GET/POST bearer+UA+headers+body ; `json_path` avant flatten ; méthode non supportée→err ; **SSRF** url arbitraire avec jeton attaché (exfiltration du bearer).

## `mongo.rs`
- **[TC]** round-trip insert_many→find ; upsert `replace_one` multi-clés ; filtre vide→tout ; database/collection requis ; upsert sans conflict_key→err ; lot vide→no-op ; filtre BSON invalide→err ; `mongo_uri` (uri/url/host).
- 🔴 **[SEC]** injection NoSQL `$where`/`$expr`/`$function` passés tels quels à `to_document` ; opérateurs `$gt` via entrée non assainie → contournement ; URI sans TLS + mot de passe non URL-encodé (ligne 122).

## `redis.rs`
- **[TC]** round-trip set→get (parse JSON) ; del ; rpush→lrange ; hgetall ; publish ; `keys` (pattern défaut `*`) ; `lrange` bornes ; chaque op exige key/channel ; operation inconnue→err ; `string_value`/`parse_maybe_json`/`redis_url` (unitaires).
- 🔴 **[SEC]** `KEYS` O(N) bloquant (ligne 42) — préférer `SCAN` ; `redis://:{pw}@host` (ligne 139) sans TLS + mot de passe non encodé.

## `ftp.rs` / `sftp.rs`
- **[TC]** FTP : round-trip write→read (conteneur pure-ftpd/alpine-ftp) ; host/path requis ; user/password défauts ; operation inconnue/fichier absent→err ; login refusé→err ; hôte injoignable→err.
- 🔴 **[SEC]** FTP en clair (pas de FTPS) ; **path traversal distant** `../../etc/passwd` transmis sans confinement.
- **[TC]** SFTP : round-trip write(`create`)→read(`open`) (conteneur atmoz/sftp) ; path requis ; user défaut root ; mot de passe erroné→err ; fichier absent→err.
- 🔴 **[SEC]** `check_server_key`→toujours `Ok(true)` (lignes 24-29) : MITM, aucun known_hosts/TOFU (doit échouer sur clé inconnue après correctif) ; path traversal distant.

## `mail.rs` — IMAP
- **[TC]** lit les `limit` derniers (ENVELOPE+BODY.PEEK[TEXT])→`{from,subject,date,body}` (conteneur greenmail) ; boîte vide→0 ligne ; `limit`≥1, fenêtre `start:total` ; host/user/password requis ; mailbox défaut INBOX (inexistante→err) ; login refusé→err ; **[SEC]** TLS strict (comportement cert auto-signé GreenMail à tester).

## `google.rs` / `microsoft.rs`
- **[HTTP]** Sheets : read→`grid_to_rows` (1ʳᵉ=entêtes) ; write→`rows_to_grid` PUT RAW ; spreadsheet_id requis, range défaut ; operation inconnue→err.
- **[HTTP]** Drive : read `file_id`→download `alt=media`+décodage sinon liste `files(...)` ; write 2 étapes ; id manquant→err.
- **[HTTP]** Gmail : read liste ids+détail metadata→`gmail_summary` ; send base64url ; access_token absent→err ; non-2xx→err ; corps vide→Null.
- 🔴 **[SEC]** injection CRLF Gmail send : `To: {to}\r\nSubject: {subject}` (ligne 302) → injection Bcc/corps ; non-régression (rejet/échappement des CRLF).
- **[HTTP]** Excel : read/write range (grid) ; item_id requis. Outlook : read `$search`/send `sendMail`. Teams : read/send (`content` requis). access_token absent→err ; non-2xx→`Graph {status}`.
- **[U]** `grid_to_rows`/`rows_to_grid` cas limites (grille vide, lignes plus courtes→Null) ; `to`/`content` config sinon 1ʳᵉ ligne.

## `watch.rs` — triggers / polling
Invariants transverses par source : **premier poll = init sans rétroactif** ; **poll suivant** ne renvoie que le nouveau (curseur monotone).
- **[U]** `glob_match` (existant). **FTP** : curseur mtime lexicographique, borne 500, mdtm échoue→ignoré, filtre pattern. **SFTP** : mtime epoch numérique, répertoires exclus. **Drive** : premier→now, `modifiedTime>cursor and trashed=false`, curseur max (existant `drive_parse`). **IMAP** : dernier UID, `UID n:*` re-filtré `>last`, borne 50. **Gmail** : premier→now ms, `after:{s}` + re-filtre `internalDate>last_ms`, borne 25/10. **Telegram** : `update_id` offset+1 (existant). **Discord** : dernier id puis `after=` + reverse, curseur max (existant). Source inconnue→err (existant). Curseur IMAP/Gmail non parsable→err. **Bornes de pagination** (FTP 500, IMAP 50, Gmail 25/10, Telegram 100, Discord 50, Drive 50). **[SEC]** `folder_id`/`cursor` interpolés dans `q` Drive → pas d'injection de clause.

## `introspect.rs`
- **[U]** `assemble` sépare tables/vues/procédures (existant) ; type non supporté→« non disponible » (existant).
- **[TC/HTTP]** par connecteur (PG/MySQL/SQLite/MSSQL/Mongo/Airtable/Supabase/Baserow/NocoDB) : tables+vues+colonnes+routines ; SQLite via ident validé (pas d'interpolation) ; auth invalide/base inexistante→err.

## `test.rs` — bouton « Tester »
- Un cas **succès** + **échec auth** + **hôte injoignable** par type (PG/MySQL/MariaDB/SQLite/MSSQL/Mongo/Redis/FTP/SFTP/IMAP + HTTP/GraphQL/Airtable/Supabase/Baserow/NocoDB/Snowflake/Telegram/Discord/Google/Microsoft/Reddit/file) ; existants (`sqlite_ok`, `postgres_bad_password`, `unknown_type`).
- 🔴 **[SEC]** SSRF via test (`http`/`graphql`/`discord webhook_url` URL arbitraire → sonde réseau interne/metadata) ; **borne temps** 15 s (côté gRPC)→`ok=false` « délai dépassé ».

## `scripts.rs` + `guests/{js,py}` — scripting sandboxé
### Contrat E/S
- **[SANDBOX]** JS `filter/map` (existant) ; dernière expression=sortie, tableau→lignes, scalaire→1, null/undefined→0 ; PY `output=[...]` (existant) ; stdlib gelée (re/math/datetime/collections/json) (existant) ; `config.code` requis→err ; erreur syntaxe/runtime→message (existants) ; gros round-trip préservé.
### Évasion (doivent ÉCHOUER l'évasion) — **[SANDBOX][SEC]**
- JS **fichier** (`require('fs')`, `Deno`, `process`) indéfinis (existant partiel) ; PY `open('/etc/passwd')`, `import os; os.listdir` → échec ; **réseau** (`fetch`, `XMLHttpRequest`, `socket`) indisponible ; **env** `os.environ`/`getenv` vide ; **commandes** `os.system`/`subprocess`/`ctypes` échec ; **horloge/aléa** `Date.now`/`Math.random`/`time.time` sans horloge hôte (déterministe) ; `__import__` module natif hors stdlib→échec.
### Limites de ressources — **[SANDBOX]**
- fuel CPU JS `while(true)` (existant) et PY (existant) ; **mémoire max** allocation > `max_memory_mb`→abort ; **clamp** `<16→16`, `>4096→4096` (unitaire) ; **stdout 64 Mo** tronqué/parse propre ; **stderr 64 Ko** borné ; stdout non-UTF8/JSON piégé→« illisible » ; stdin JSON profond→erreur propre (pas de SO hôte) ; **isolation** entre exécutions (pas d'état partagé) ; `instances(2)` refuse la 3ᵉ ; runtime absent→message « compiler guests/ ».

## `plugins.rs` (moteur) + validation manifest (API)
- **[SANDBOX]** `run_plugin` : transforme (`transformer/v1`) (existant) ; erreur propre (existant) ; non installé→err (existant) ; **confinement DATA_DIR** relatif/absolu refusé (existant partiel — ajouter absolu) ; **isolation inter-workspace** (nom non injecté inaccessible) ; **cache** `CachedModule{mtime,len}` (recompile si changé, réutilise sinon) ; mêmes limites sandbox ; sortie Array/Null/scalaire.
- **[U/NEG]** manifest (**dans `integrateur-api`**) : valide (existant) ; name regex (existant) ; version >32→err ; **type connector→501** (existant) ; type inconnu→400 ; interface≠`transformer/v1`→400 (existant) ; taille ≤50 Mo ; **magic `\0asm`** ; base64 invalide→400 ; stockage `DATA_DIR/plugins/{ws}/{name}/` + upsert ; RBAC (install/uninstall admin, list viewer).

## `grpc.rs`
- **[U]** `ExecutePipeline` : execution_id vide / template invalide→`invalid_argument` ; sinon stream ; `apply_target` (prune_to / solo_with_input / JSON invalide→err) ; `CancelExecution` (connu→cancelled+token annulé, inconnu→false) ; `HealthCheck` (running_executions) ; `DebugPipeline` (1er msg DebugStart sinon err) ; `TestConnection` (échec métier→ok=false, timeout 15 s) ; `PollTrigger` (fusion config, timeout 30 s, échec→ok=false curseur inchangé) ; `IntrospectConnection` (timeout 30 s, échec→schema `{}`) ; `CompilePipeline`→`unimplemented` (non-régression AOT).
- 🔴 **[SEC]** `max_parallel_branches` **non borné** (build_options lignes 37-41) : `100000`→DoS ; `max_memory_mb` jusqu'à 4 Go × N branches→DoS ; `max_execution_time_s` sans plafond ; **absence totale d'auth** (main.rs : n'importe quel client atteignant le port → ExecutePipeline/TestConnection/Introspect → SSRF) ; canaux mpsc bornés (256/16) backpressure ; `target_input_json` géant→err propre ; même `execution_id` → écrasement du token (documenter).

---

# Non-régression sécurité (moteur — localisation exacte)
| Faille | Fichier:ligne | Cas |
|---|---|---|
| Récursion évaluateur | `expr.rs` parse_operand/unary | profondeur bornée, fuzz |
| Injection CSV | `parsers.rs:147` write_csv | neutralisation `= + - @` |
| Fuite `{{env.*}}` | `vars.rs:88` | allowlist |
| Postgres NoTls | `connectors.rs:675` | non chiffré |
| MSSQL trust_cert | `mssql.rs:34` | cert auto-signé (MITM) |
| Mongo URI sans TLS / mdp non encodé | `mongo.rs:122` | + injection `$where` |
| Redis URL sans TLS / KEYS bloquant | `redis.rs:42,139` | SCAN, encodage |
| SFTP clé hôte acceptée | `sftp.rs:24` | MITM known_hosts |
| FTP clair / traversal | `ftp.rs` | FTPS, confinement |
| CRLF Gmail send | `google.rs:302` | échappement en-têtes |
| SSRF http/rest/test | `connectors.rs`, `rest.rs`, `test.rs` | metadata/IP privées |
| gRPC sans auth | `main.rs` | mTLS/jeton |
| Quotas non bornés | `grpc.rs:37-46` + `scripts.rs:183` | plafonds parallélisme/mémoire |

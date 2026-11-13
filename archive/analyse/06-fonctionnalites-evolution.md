# Analyse produit — fonctionnalités : améliorer l'existant & ouvrir de nouvelles pistes

> Objectif directeur : **faciliter l'intégration de données pour un utilisateur pressé**
> (moins de clics, plus de défauts intelligents, assistance). Ce document s'appuie sur
> l'inventaire factuel du moteur (27 connecteurs, 7 transformations, 6 parsers, 6 types
> de déclencheurs, scripting JS/Python + plugins WASM) et de la surface produit (Studio,
> ops, admin, partage, publication API). Il complète [02-fonctionnalite-ux.md](02-fonctionnalite-ux.md)
> qui traite l'ergonomie fine de l'éditeur.
>
> L'outil est déjà **remarquablement complet** pour une v1 : DAG parallèle, sous-pipelines,
> checkpoints/reprise, debug pas-à-pas, exécution partielle « test de nœud », versionnage,
> ACL, publication webhook, introspection de schéma, 6 familles de déclencheurs. Les pistes
> ci-dessous visent à transformer une base technique solide en **produit sans friction**.

---

# Partie 1 — Fonctionnalités existantes : ce qui devrait être amélioré

Classées par impact sur la facilité d'usage.

## 1.1 — Le langage d'expressions est trop pauvre *(impact : Élevé)*
`expr.rs` ne fait que comparaison + logique : **pas d'arithmétique, pas de fonctions**
(`row.prix * 1.2`, `upper(row.nom)`, `now()`, `concat`, `substring`, formatage de date… :
tout est impossible). Or « calculer un champ dérivé », « normaliser une casse », « formater
une date », « concaténer nom+prénom » sont **le pain quotidien** de l'intégration de données.
Aujourd'hui l'utilisateur doit tomber dans un nœud `script/javascript` pour la moindre
opération triviale — l'exact opposé de « fainéant ».

**À améliorer** : enrichir le mini-langage (utilisé par `filter`, `if_else`, `switch`,
`map/set`) avec :
- arithmétique (`+ - * / %`), concaténation ;
- une bibliothèque de fonctions : chaînes (`upper/lower/trim/replace/split/substring/len`),
  nombres (`round/floor/abs/min/max`), dates (`now/today/date_format/date_add/date_diff/parse_date`),
  logique (`coalesce/if/default`), encodage (`json_parse/json_stringify/base64`).
- Parser l'expression **une seule fois** en AST (résout aussi le point perf [P1](03-performance.md)).

C'est, à mon sens, **l'amélioration au meilleur rapport valeur/effort** du produit.

## 1.2 — Le mapping de champs n'est visuel que pour l'écriture connecteur *(impact : Élevé)*
`ConnectorPanel` offre un beau **mapping de colonnes** (auto/personnalisé, source `field`/`const`)
pour l'écriture vers une base. Mais la transformation générale `transform/map` se configure
en **JSON brut** (`operations`). Un utilisateur qui veut juste renommer/sélectionner/dériver
des colonnes doit écrire du JSON.

**À améliorer** : offrir le même éditeur visuel de mapping (glisser une colonne source vers
une cible, renommer, dériver via expression 1.1) pour `transform/map` — et idéalement un
**mappeur source→destination** proposant les correspondances par nom (voir 2.2).

## 1.3 — Découvrabilité des connecteurs *(impact : Élevé — déjà noté en [02](02-fonctionnalite-ux.md))*
Les 24 services connecteurs sont masqués derrière un unique nœud « Connexion », et pour les
connecteurs **non tabulaires** l'id de connexion se tape à la main (pas de menu déroulant ni
de « + créer »). L'introspection de schéma n'existe que pour les 10 connecteurs tabulaires.

**À améliorer** : sélecteur de connexion (liste + création inline, filtré par type) pour
**tous** les connecteurs ; étendre l'introspection/aperçu aux services qui le permettent
(Sheets, Airtable déjà, etc.). Rendre les services visibles/recherchables dans la bibliothèque
(quitte à les regrouper visuellement) plutôt que cachés.

## 1.4 — Planification : le builder convivial n'est pas dans l'éditeur *(impact : Moyen — déjà noté)*
`ScheduleBuilder` (presets horaires) existe et est abouti, mais `TriggersPanel` (dans le
Studio) impose une **expression cron brute** pour le type `cron`. → Brancher `ScheduleBuilder`
dans `TriggersPanel`.

## 1.5 — Gestion d'erreur : robuste mais aveugle *(impact : Moyen)*
Chaque nœud a `on_error` (stop/continue) + `retry_count`/`retry_delay`. C'est bien, mais :
- `continue` fait sortir le nœud **vide** — les lignes en échec sont **perdues sans trace**
  (pas de « dead-letter », pas de sortie d'erreur routable) ;
- pas de **branche d'erreur** (`on_error → port error`) permettant de router les lignes
  rejetées vers un autre traitement/notification ;
- pas de politique de backoff exponentiel.

**À améliorer** : ajouter un **port de sortie « erreur »** optionnel par nœud (les lignes en
échec y sont routées avec le message), une file de rejets consultable, et un backoff configurable.

## 1.6 — `control/foreach` simplifié *(impact : Moyen)*
Aujourd'hui `foreach` ne fait qu'« exploser » un tableau en lignes ; l'exécution d'un
**sous-graphe par élément** est notée reportée. Beaucoup de scénarios (« pour chaque fichier,
faire X puis Y ») ne sont pas exprimables sans détour.

**À améliorer** : itération réelle sur un sous-graphe (ou documenter clairement le patron
de remplacement via `pipeline/call`).

## 1.7 — Connecteur HTTP sans pagination ni rate limiting *(impact : Moyen)*
`http_request` fait un appel simple ; la pagination auto et le rate limiting sont notés
« itération suivante ». Or récupérer une API paginée est un cas d'intégration ultra-fréquent.

**À améliorer** : pagination déclarative (curseur/offset/page/`Link` header), respect des
`Retry-After`/429, et concurrence bornée. (Recoupe la perf : client HTTP réutilisé, [connecteurs](03-performance.md).)

## 1.8 — Observabilité de l'exécution *(impact : Moyen)*
L'historique, les logs et des stats existent (ops). Manquent pour diagnostiquer vite :
- **temps et volume par nœud** (où ça coince, combien de lignes) ;
- distinction claire **brouillon exécuté** vs **version publiée** (aujourd'hui chaque run
  manuel republie une version immuable → historique pollué, déjà noté en [02](02-fonctionnalite-ux.md)) ;
- **diff entre deux versions** d'un pipeline (le rollback existe, pas la comparaison) ;
- observabilité des **sous-pipelines** (exécutés sans événements ni checkpoint aujourd'hui).

## 1.9 — Éditions mineures de confort *(impact : Faible)*
- `script/python` édité avec coloration **JavaScript** (`CodeEditor` ne gère que js/json) → ajouter le mode Python.
- `parser/toml` **implémenté mais non exposé** au catalogue ; `transform/passthrough` idem (interne).
- SQL Server en écriture **insert seulement** (pas d'upsert) ; Snowflake sans mode write structuré → homogénéiser.
- Aperçu de données : ajouter le **typage des colonnes** et un mode « voir N lignes » à la demande.

---

# Partie 2 — Fonctionnalités absentes : ce qui pourrait être ajouté

Priorisées par valeur pour « faciliter l'intégration ». Les repères concurrentiels (n8n,
Zapier, Make, Airbyte, Fivetran, Talend) sont donnés pour situer, pas pour copier.

## 2.1 — ⭐ Assistance IA (le différenciateur pour un utilisateur « fainéant ») *(valeur : Très élevée)*
Il n'existe **aucun nœud ni assistant IA** aujourd'hui. C'est LA opportunité produit, alignée
avec l'objectif « le moins d'effort possible » :
- **Nœud IA/LLM** (via l'API Claude) : « extraire », « classer », « résumer », « traduire »,
  « normaliser » des données en langage naturel, ou transformer du texte non structuré
  (emails IMAP, PDF, HTML scrapé) en lignes structurées — cas d'intégration très courant et
  aujourd'hui impossible sans script.
- **Génération d'expression / de transformation par prompt** : « garde les commandes > 100 €
  du mois dernier » → génère la condition `filter` (langage 1.1). Abaisse radicalement la barrière.
- **Construction de pipeline assistée** : « connecte Postgres à Google Sheets tous les matins »
  → propose le graphe. (Onboarding zéro-friction.)
- **Mapping de schéma automatique** (voir 2.2).

Recommandation : commencer par le **nœud IA** + **génération d'expressions**, tous deux
appuyés sur les briques existantes (catalogue de nœuds, langage d'expressions).

## 2.2 — Mappeur de schéma source → destination *(valeur : Élevée)*
Quand on relie une source à une destination, proposer automatiquement les correspondances de
colonnes (par nom exact, puis fuzzy, puis IA), avec conversion de type suggérée. C'est le cœur
de l'ergonomie d'Airbyte/Fivetran/Talend. S'appuie sur l'introspection déjà présente.

## 2.3 — Nœuds de transformation manquants *(valeur : Élevée)*
Le socle (filter/map/join/aggregate/sort/dedup) est bon mais il manque des opérations très
demandées en intégration :
- **Aplatir / dénormaliser du JSON imbriqué** (`unnest`/`flatten`) et l'inverse (`nest`) ;
- **Pivot / unpivot** (long ↔ large) ;
- **Lookup / enrichissement** (joindre une table de référence par clé, façon `vlookup`) ;
- **Cast de types** dédié (dates, nombres, booléens) et **validation / qualité de données**
  (asserter un schéma, router les lignes invalides vers une sortie d'erreur — voir 1.5) ;
- **Split/merge de colonnes**, **fill/coalesce**, **échantillonnage/limite**, **fenêtres** (running total).

## 2.4 — Bibliothèque de modèles prêts à l'emploi (recettes) *(valeur : Élevée)*
Aucune galerie de pipelines pré-construits (l'onboarding crée un seul graphe exemple). Pour un
utilisateur pressé, **partir d'une recette** (« Sync CRM → entrepôt quotidien », « CSV FTP →
PostgreSQL », « Webhook → Slack/Teams ») en un clic est décisif (modèle Zapier/Make « templates »).
Les briques existent : entités `templates`, `presets`, export/import/copie JSON. Il « suffit »
d'une galerie curatée + un bouton « Utiliser ce modèle ».

## 2.5 — Connecteurs à fort effet de levier *(valeur : Élevée)*
La couverture est déjà large, mais pour l'intégration de données « sérieuse » il manque :
- **Stockage objet** : S3 / GCS / Azure Blob (aujourd'hui seulement fichiers locaux + FTP/SFTP/Drive) — **gap notable**.
- **Entrepôts** : BigQuery, Redshift (Snowflake est là).
- **SaaS métier** : Salesforce, HubSpot, Stripe, Shopify — les plus demandés côté « business ».
- **Formats** : Parquet/Avro (annoncés), compression gzip/zip, Excel append.
- **File/streaming** : Kafka (si cas d'usage temps réel).

Le système de **plugins WASM** existe déjà, mais les plugins de **type `connector` sont
aujourd'hui explicitement refusés** (501, l'accès réseau sandboxé restant à définir —
`plugins.rs:71`) : seuls les plugins `transformer` sont acceptés. Débloquer les connecteurs
communautaires (accès réseau sandboxé maîtrisé) en ferait un **marketplace** qui démultiplierait
la couverture sans tout porter en interne.

## 2.6 — Publier un pipeline en **API synchrone** (pas seulement webhook fire-and-forget) *(valeur : Élevée)*
`ApiPublishModal` publie un webhook `POST` qui **déclenche** une exécution, mais ne **renvoie
pas le résultat** transformé au client (méthode figée à POST, pas de mapping de réponse).
Pouvoir exposer un pipeline comme **API REST qui répond avec les données transformées**
(request→transform→response) ouvre tout le cas « micro-service de données / transformation à la
volée ». À ajouter : GET, mapping de la réponse, code de statut, éventuel cache.

## 2.7 — Synchronisation incrémentale / CDC *(valeur : Élevée pour les gros volumes)*
Les connecteurs BD ne font que des requêtes complètes ; `connector_watch` fait du polling à
curseur pour fichiers/mail. Manquent : **extraction incrémentale** (colonne watermark
`updated_at`/`id`), **backfill**, et idéalement **CDC** (logical replication Postgres). C'est
ce qui distingue un outil d'intégration d'un simple ETL de démo, et évite de recharger tout à
chaque run.

## 2.8 — Coffre à secrets & gestion des connexions *(valeur : Moyenne)*
Aujourd'hui : credentials chiffrés par connexion + `{{env.*}}` brut (par ailleurs risqué, cf.
sécurité). Ajouter un **coffre à secrets par workspace** référencé par nom (`{{secret.nom}}`),
un **test de santé périodique** des connexions (badge « connexion OK/expirée »), et le
**rafraîchissement OAuth visible**. Améliore sécurité **et** confort.

## 2.9 — Tests, validation & environnements *(valeur : Moyenne)*
- **Jeux de test / fixtures** attachés à un pipeline + assertions (« la sortie doit avoir N
  colonnes, pas de null sur `email` ») pour valider avant publication.
- **Détection de dérive de schéma** (la source a changé de colonnes → alerte).
- **Environnements** dev/prod avec jeux de variables et **promotion** d'une version d'un env à
  l'autre (les variables `{{var.*}}` existent déjà comme fondation).

## 2.10 — Alerting & supervision proactive *(valeur : Moyenne)*
Les notifications (in-app/email/webhook) existent à la fin d'exécution. Manquent : **alertes
sur seuils** (taux d'échec, dépassement de durée/SLA, 0 ligne traitée), **résumé quotidien**,
et **relance depuis l'échec** en un clic. Réutiliser les connecteurs Teams/Discord/Telegram
existants comme canaux d'alerte serait quasi gratuit.

## 2.11 — Connexion utilisateur par SSO / OAuth *(valeur : Moyenne)*
Le login utilisateur ne se fait aujourd'hui **que par email + mot de passe** : `oauth_login`
(« Se connecter avec Google/Microsoft/GitHub ») est un **stub explicite (501, prévu T-021)**.
Pour un usage en entreprise, le SSO (Google Workspace / Microsoft Entra / SAML) réduit la
friction d'accès et centralise la sécurité. Les briques OAuth existent déjà (utilisées pour les
connecteurs) — à réorienter vers l'authentification des comptes. À coupler avec les flux de
cycle de vie manquants (invitation, vérification d'email — cf. [SA5](05-securite-approfondie.md#sa5)).

## 2.12 — Reprise & rejeu fidèles *(valeur : Confort)*
`resume` (reprise depuis checkpoint) fonctionne mais **ne rejoue pas les variables surchargées**
du run initial (il repart des defaults du template — `executions.rs:283`). Un « rejouer à
l'identique » (mêmes variables, même payload de déclencheur) est attendu pour le
débogage/réexécution. De même, les notifications d'annulation ne sont pas émises en v1.

## 2.13 — Collaboration & organisation *(valeur : Confort)*
Tags de templates présents ; manquent : **dossiers/arborescence**, **recherche globale**
élargie (la palette ne couvre pas connexions/exécutions), **favoris/récents épinglés**,
**commentaires/documentation** sur un pipeline, **piste de migration** depuis n8n/Zapier/Make
(import de leurs exports).

---

# Priorisation suggérée (avant la mise en PROD)

| Rang | Chantier | Partie | Valeur | Effort estimé |
|---|---|---|---|---|
| 1 | **Langage d'expressions enrichi** (arithmétique + fonctions) | 1.1 | Très élevée | Moyen |
| 2 | **Nœud IA + génération d'expressions par prompt** | 2.1 | Très élevée | Moyen |
| 3 | **Sélecteur de connexion universel** + introspection élargie | 1.3 | Élevée | Faible |
| 4 | **Mapping visuel** `transform/map` + mappeur source→destination | 1.2 / 2.2 | Élevée | Moyen |
| 5 | **Galerie de modèles / recettes** en un clic | 2.4 | Élevée | Faible-Moyen |
| 6 | **Sortie d'erreur routable** + file de rejets | 1.5 | Élevée | Moyen |
| 7 | **Nœuds transfo manquants** (flatten, lookup, cast, validation) | 2.3 | Élevée | Moyen |
| 8 | **API synchrone** (réponse mappée) + GET | 2.6 | Élevée | Moyen |
| 9 | **Connecteur stockage objet S3/GCS/Blob** | 2.5 | Élevée | Moyen |
| 10 | Pagination/rate-limit HTTP · ScheduleBuilder dans l'éditeur | 1.7 / 1.4 | Moyenne | Faible-Moyen |

**Lecture rapide** : les rangs 1 à 5 sont, ensemble, ce qui aurait le plus d'effet sur
« un utilisateur fainéant intègre ses données sans effort », pour un coût raisonnable puisqu'ils
réutilisent des briques déjà en place (catalogue de nœuds, langage d'expressions, introspection,
entités templates/presets, API Claude). Ce sont mes candidats prioritaires **avant la PROD**.

> Note transverse : plusieurs de ces chantiers ont un **double bénéfice** documenté ailleurs —
> le langage d'expressions parsé en AST améliore aussi la performance ([P1/P2](03-performance.md)),
> et le coffre à secrets réduit le risque `{{env.*}}` ([SA1/S11](05-securite-approfondie.md)).

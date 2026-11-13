# Stratégie de tests de pipelines — couvrir un maximum de combinaisons

> Question : « créer des tests de pipelines avec un maximum de combinaisons et de paramètres —
> comment faire ? » Réponse courte : **on ne teste pas tout** (c'est combinatoirement impossible),
> on emploie des **stratégies qui maximisent la couverture sans explosion**. Ce document les décrit,
> ancrées sur la stack (Rust, moteur gRPC, `catalog.ts` comme source de vérité des nœuds/paramètres).

## Le problème : l'explosion combinatoire

≈ 50 types de nœuds × 27 connecteurs × plusieurs paramètres chacun (avec des domaines de valeurs
variés) × formes de données (vide, 1, N lignes, nuls, unicode, types mixtes) × topologies de graphe.
Le **produit cartésien complet se compte en milliards** — intestable. Toute stratégie « je teste
toutes les combinaisons » est vouée à l'échec. L'objectif réaliste : **attraper les bugs
d'interaction et de robustesse avec un nombre de tests raisonnable**.

## L'autre difficulté : l'oracle

Pour un outil de données, la vraie question n'est pas « générer beaucoup d'entrées » (facile) mais
**« comment savoir si la sortie est juste ? »** (le *problème de l'oracle*). Écrire la sortie
attendue à la main pour des milliers de cas est impossible. La solution : tester des **propriétés et
des relations** plutôt que des valeurs exactes (stratégies S1/S3 ci-dessous).

## État des lieux (aujourd'hui)

- **166 tests unitaires** (`#[cfg(test)]`) sur 29 fichiers + 1 test d'intégration (`tests/engine_e2e.rs`). Bonne base par module (`expr`, `transform`, `parsers`, `rbac`, `crypto`…).
- **Absents** : property-based (`proptest`/`quickcheck`), fuzzing (`cargo-fuzz`), snapshot (`insta`), services réels en test (`testcontainers`), mocks HTTP (`wiremock`), benchmarks (`criterion`).
- CI : lint + tests, avec un service Postgres. Skill `verify` pour la validation en conditions réelles (stack locale + navigateur).

---

## Les 6 stratégies (et l'outil Rust associé)

### S1 — Property-based testing (`proptest`) → « un maximum de combinaisons »
Le moteur **génère des milliers d'entrées valides aléatoires** ; on n'assère pas la sortie exacte
mais des **invariants** qui doivent *toujours* tenir. C'est la réponse directe à « un maximum de
combinaisons ».

```rust
proptest! {
    // Filtrer ne peut jamais produire plus de lignes qu'en entrée, ni planter.
    #[test]
    fn filter_ne_grossit_jamais(rows in any_rows(), cond in any_condition()) {
        let out = run_filter(&rows, &cond)?;
        prop_assert!(out.len() <= rows.len());
    }
}
```

Où l'appliquer : `expr`, `transform` (filter/map/join/aggregate/sort/dedup), `parsers`. Bénéfice
transverse : ce type de test **aurait attrapé** la récursion non bornée de `expr` et les bombes de
parseurs relevées en [sécurité](05-securite-approfondie.md#s20).

### S2 — Combinatoire par paires (pairwise / t-wise) → « un maximum de paramètres »
Au lieu de toutes les combinaisons de paramètres, couvrir **toutes les paires de valeurs** (t-wise) :
empiriquement, la majorité des bugs d'interaction impliquent 2 paramètres. Passe de *milliards* à
*quelques centaines* de cas. Outils : **PICT** (Microsoft, CLI) ou une génération pairwise maison ;
on produit la table de cas, puis on l'exécute.

Exemple pour `connector/file_write` : `format` {csv, json, jsonl, xlsx} × `mode` {overwrite, append}
× `lignes` {0, 1, N} × `colonnes` {ascii, unicode, nulls} → le pairwise en couvre l'essentiel en
~15 cas au lieu de 72.

### S3 — Tests métamorphiques → l'oracle pour les transformations
Quand on ne connaît pas la « bonne » sortie, on teste des **relations** entre entrées/sorties :
- `sort` est **idempotent** : `sort(sort(x)) == sort(x)`.
- `dedup` est idempotent ; `filter(p)` puis `filter(p)` == `filter(p)`.
- `map rename a→b` puis `rename b→a` == identité.
- `parse ∘ stringify == identité` (csv/json/yaml) — test de **round-trip**.
- `count(filter(x)) <= count(x)` ; `join inner ⊆ join left ⊆ join outer`.

Ces relations valent pour **toutes** les entrées → se combinent parfaitement avec S1 (proptest génère, la relation sert d'oracle).

### S4 — Fuzzing (`cargo-fuzz`) → robustesse / anti-DoS
Injecter du **JSON de pipeline et des données aléatoires/mutés** ; l'assertion est minimale mais
cruciale : **jamais de panic, de boucle infinie, de dépassement mémoire** (le moteur borne déjà via
fuel/StoreLimits — le fuzz le vérifie). Cible prioritaire : `parsers` (csv/xml/html/yaml → bombes),
`expr` (profondeur), `template` (graphes dégénérés). Recoupe directement les risques
[S6/S8/S20/S21](05-securite-approfondie.md).

### S5 — Snapshot / golden (`insta`) → non-régression
Pour un jeu de **pipelines représentatifs**, figer la sortie en « golden » ; toute dérive future
est signalée et revue. Idéal pour verrouiller le comportement observé une fois qu'il est correct.

### S6 — Tests de contrat des connecteurs (`testcontainers` + `wiremock`)
Les connecteurs ne se testent bien que contre de **vrais services éphémères** :
- **`testcontainers`** : Postgres, MySQL, SQLite (fichier), MongoDB, Redis, et conteneurs FTP/SFTP/SMTP/IMAP.
- **`wiremock`/`mockito`** : simuler HTTP/REST/GraphQL/Airtable/Supabase/… (réponses, pagination, 429, erreurs).

Le test de référence par connecteur est le **round-trip** : *écrire* des lignes → *relire* →
**asserter l'égalité**. C'est exactement votre idée de **réconciliation** (Outil A du [doc 09](09-outils-complementaires.md))
réutilisée comme **oracle de test** — un joli effet de levier.

---

## Le levier central : générer l'espace de test depuis le catalogue

Ne **pas** maintenir les combinaisons à la main. `catalog.ts` (et le registre `nodes.rs`) décrivent
déjà chaque nœud, ses champs et leurs domaines. On en dérive **par programme** :
1. pour chaque type de nœud, ses paramètres et un **petit ensemble de valeurs représentatives** ;
2. un générateur **pairwise (S2)** produit les combinaisons ;
3. il **assemble des graphes valides** (source → transformation(s) → destination) et les exécute
   via l'orchestrateur (en mémoire, sans gRPC — les tests d'`orchestrator.rs` montrent que c'est faisable).

Avantage décisif : **quand on ajoute un nœud ou un paramètre, la matrice de test s'étend
automatiquement**. Les tests restent synchrones avec le produit.

### Valeurs représentatives (partitions d'équivalence + valeurs limites)
« Un maximum de paramètres » *utile* = pour chaque champ, le **petit** ensemble de valeurs qui
révèle les bugs, pas toutes les valeurs possibles :
- Collections : **vide, 1, N** (grand).
- Chaînes : ascii, **unicode/emoji**, très longue, avec délimiteurs/`\r\n`, `= + - @` (injection CSV).
- Nombres : `0`, négatif, décimal, très grand, `NaN`-like.
- Présence : valeur, **null**, champ absent.
- Structures : plat, **imbriqué profond**, tableaux hétérogènes.

---

## Les invariants/oracles à coder (le cœur du dispositif)

Applicables à quasiment tout pipeline généré :
- **Pas de panic / pas de hang** (S4) ; erreurs remontées proprement.
- **Déterminisme** : même entrée → même sortie (attention : voir [SC4](05-securite-approfondie.md#sc4), l'horloge/aléa hôte cassent le déterminisme — à neutraliser en test).
- **Schéma de sortie cohérent** (colonnes attendues, types).
- **Bornes de volume** : `sortie ≤ entrée` pour filter/dedup ; pas d'explosion mémoire.
- **Respect des limites** : fuel, mémoire, timeout effectivement appliqués.
- **Round-trip** parse/stringify et write/read (S3, S6).
- **Relations métamorphiques** par transformation (S3).

---

## Plan concret pour ce projet (pyramide, du plus rentable au plus lourd)

| Niveau | Quoi | Outils | Fréquence CI |
|---|---|---|---|
| 0 (existe) | Tests unitaires par module | `#[test]` | chaque PR |
| **1** | **Property + métamorphique** sur `expr`/`transform`/`parsers` | `proptest` | chaque PR |
| **2** | **Intégration orchestrateur** : graphes générés (pairwise) exécutés **en mémoire** | générateur maison + PICT | chaque PR |
| **3** | **E2E connecteurs** : round-trip via services réels/mocks | `testcontainers`, `wiremock` | PR (rapides) / nightly (lourds) |
| **4** | **Fuzzing + soak** (longue durée) | `cargo-fuzz` | nightly |

**Mesure & entretien** :
- **Couverture de code** (`cargo-llvm-cov`) pour visualiser les trous.
- **Corpus de régression** : chaque bug trouvé → un cas figé (S5) qui ne doit plus jamais repasser.
- **Matrice de couverture nœud × paramètre** générée, pour voir ce qui est réellement exercé.

---

## Par où commencer (ROI décroissant)
1. **`proptest` + relations métamorphiques** sur `expr`, `transform`, `parsers` — effort faible,
   attrape immédiatement des bugs de correctness **et** les failles déjà identifiées (récursion, bombes).
2. **Générateur de graphes pairwise** (S2) piloté par le catalogue, exécuté en mémoire (S niveau 2) —
   c'est *le* « maximum de combinaisons » demandé, de façon soutenable.
3. **`cargo-fuzz` sur les parseurs** — robustesse/DoS.
4. **`testcontainers` pour les connecteurs SQL/NoSQL** — round-trip = réconciliation.

---

## Le pendant *produit* (pour l'utilisateur, à ne pas confondre)

Tout ce qui précède teste **le produit** (votre travail). Il existe un besoin distinct : permettre à
**l'utilisateur** de tester **ses** pipelines — cf. [doc 06 §2.9](06-fonctionnalites-evolution.md) :
- **fixtures + assertions** attachées à un pipeline (« la sortie a N colonnes, pas de null sur `email` ») ;
- **exécution sur échantillon** (N lignes) avant publication (l'exécution partielle existe déjà) ;
- **détection de dérive de schéma** (comparateur/réconciliation, Outil A du [doc 09](09-outils-complementaires.md)).

Les deux se nourrissent : le moteur de comparaison sert **d'oracle** côté produit *et* de **contrat**
côté tests connecteurs.

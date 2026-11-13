# Vision stratégique — voir plus loin, viser plus haut

> Les documents [02](02-fonctionnalite-ux.md) et [06](06-fonctionnalites-evolution.md) répondent à
> « comment rendre l'outil meilleur ». Celui-ci répond à une autre question : **quelle catégorie
> ce produit peut-il posséder, et que faut-il oser pour y arriver ?** C'est un document de cap,
> volontairement ambitieux, mais ancré sur ce qui existe déjà dans le code.

---

## 1. Le constat qui change tout

Tel quel, le produit est un **excellent « n8n-like »** : canevas de nœuds, connecteurs,
déclencheurs, exécutions. Le danger n'est pas technique — le socle est solide — il est
**stratégique** : ce marché est encombré (Zapier, Make, n8n, Workato, Airbyte, Fivetran, Talend)
et se gagne rarement par « le même produit, en un peu mieux ».

La bonne question n'est donc pas *« quels nœuds ajouter ? »* mais *« quel est le vrai travail de
l'utilisateur, et peut-on le faire disparaître ? »*.

Le vrai travail n'est pas « dessiner un pipeline ». C'est **« que mes données arrivent au bon
endroit, propres, à l'heure, et que je sois prévenu si ça casse »**. Le pipeline est un *moyen*,
pas une fin. Un utilisateur pressé ne veut pas construire un graphe : il veut un **résultat**.

**Thèse directrice** : passer d'un *outil qui exécute des pipelines que l'humain construit* à une
**plateforme qui atteint un objectif d'intégration que l'humain décrit et supervise**. Le canevas
ne disparaît pas — il change de rôle : de *surface d'auteur* à **surface de confiance et de contrôle**.

---

## 2. Trois horizons

| Horizon | Nature | Ce qu'on livre | Ce que ça prouve |
|---|---|---|---|
| **Maintenant** (0-6 mois) | Rattraper la friction | Chantiers du [doc 06](06-fonctionnalites-evolution.md) : expressions riches, nœud IA, sélecteur de connexion, recettes, mapping visuel | « Aussi simple que les meilleurs » |
| **Ensuite** (6-18 mois) | Basculer l'usage | **Intégration par l'intention** + **pipelines auto-réparants** + **couche sémantique** | « Plus simple que quiconque » |
| **Au-delà** (18 mois +) | Posséder une catégorie | **Plateforme souveraine, embarquable et agentique** d'intégration de données | « Une catégorie à nous » |

Le point clé : les paris « Ensuite » et « Au-delà » ne sont atteignables que si on **plante les
bonnes graines maintenant** (section 6). C'est le rôle de ce document : éviter de se peindre dans
un coin avec des choix v1 qui interdiraient la suite.

---

## 3. Les grands paris

### Pari A — L'intention d'abord : « décris, ne dessine pas »
L'utilisateur écrit *« chaque matin, prends les nouvelles commandes Shopify, enlève les doublons,
et ajoute-les dans Google Sheets ; préviens-moi sur Teams si ça échoue »* — et la plateforme
**produit le pipeline, la connexion, la planification et l'alerte**. Il n'ouvre le canevas que pour
*valider et ajuster*.

C'est la conséquence logique de « l'utilisateur est fainéant » poussée à son terme. Le canevas
node-based devient le **plan lisible et auditable** de ce que l'IA a compris — la confiance sans
la corvée. Aucun concurrent grand public n'a encore *vraiment* réussi ce basculement ; la fenêtre
est ouverte.

*Brique existante* : catalogue de nœuds structuré, langage d'expressions, entités templates.
Il « manque » l'orchestration IA (API Claude) — cf. [doc 06 §2.1](06-fonctionnalites-evolution.md).

### Pari B — Des pipelines qui se réparent seuls
La première cause d'abandon d'un outil d'intégration, c'est **le pipeline qui casse en silence**
(une colonne renommée à la source, une API qui change, un token expiré). Aujourd'hui l'utilisateur
découvre la panne… quand le résultat manque.

Le pari : un **agent de supervision** qui détecte la dérive de schéma, **propose (ou applique) le
correctif**, réessaie intelligemment, isole les lignes fautives et **explique** ce qui s'est passé
en langage clair. L'intégration devient un **agent supervisé**, pas une plomberie à surveiller.

*Brique existante* : checkpoints/reprise, gestion d'erreur par nœud, introspection de schéma,
notifications multi-canal, audit. Le saut : transformer ces signaux en **boucle autonome**.

### Pari C — La couche sémantique (le vrai fossé défensif)
Pour que A et B fonctionnent, l'IA doit comprendre *les données de l'utilisateur*, pas seulement
la syntaxe. Construire discrètement, au fil des connexions et des exécutions, un **modèle
sémantique** : catalogue des sources, **lignage** (quelle donnée vient d'où et va où), glossaire
métier (« client », « commande », « CA »), profils/qualité.

Cette couche est ce qui rend l'assistance IA *fiable* — et c'est un **actif qui grossit avec
l'usage** : plus le client s'en sert, plus la plateforme comprend son monde, plus elle devient
difficile à quitter. C'est le fossé que ni un canevas ni une liste de connecteurs ne procurent.

*Brique existante* : introspection multi-connecteurs déjà là. À capitaliser en **catalogue + lignage
persistants** plutôt que jetables.

### Pari D — Souveraineté & local-first : l'angle que les autres NE PEUVENT pas copier
Presque tous les concurrents sont **cloud-only**. Or le socle ici est **Rust + WASM + Tauri
desktop** : un moteur qui peut tourner **sur le poste, on-premise, à la périphérie**, où **la
donnée ne sort jamais**. Dans un contexte européen/industriel (RGPD, secrets industriels, données
RH/clients), c'est un **argument d'achat décisif** que Zapier/Fivetran ne peuvent pas égaler sans
se renier.

Positionnement possible : **« l'intégration de données qui reste chez vous »** — IA incluse (via
API maîtrisée ou modèle local), exécution souveraine, marque blanche. C'est un *wedge* de marché
réel, pas cosmétique.

*Brique existante* : moteur Rust/WASM autonome, sandbox sûre pour code non fiable, app Tauri,
branding/marque blanche déjà en base. Le desktop n'est pas un gadget — c'est **une thèse produit**.

### Pari E — La plateforme, pas seulement le produit
Le système de **plugins WASM** est un actif rare (sandbox déterministe, multi-langage). Trois
leviers d'effet de réseau :
1. **SDK connecteurs + marketplace** (débloquer les plugins `connector`, aujourd'hui 501) → la
   communauté étend la couverture à votre place.
2. **Embarqué / white-label** : proposer le moteur d'intégration *à l'intérieur* d'autres SaaS
   (« Powered by »). La marque blanche existe déjà — c'est un canal de distribution B2B2C.
3. **Reverse-ETL & activation** : non seulement *ingérer*, mais *renvoyer* la donnée enrichie vers
   les outils métier — là où se trouve la valeur perçue.

---

## 4. Le fossé défensif (pourquoi c'est tenable)

Un bon produit se copie ; une bonne **combinaison** se copie mal. Ici, l'empilement est singulier :

- **Moteur Rust/WASM** : performance + **sandbox sûre pour exécuter du code utilisateur/plugins**
  (peu de concurrents osent l'exécution de code non fiable ; ici c'est déjà maîtrisé).
- **Local-first / souverain** (Tauri) : un axe que les cloud-only ne peuvent pas suivre sans se cannibaliser.
- **Couche sémantique propriétaire** qui grossit avec l'usage (coût de sortie croissant).
- **IA-native** greffée sur un modèle de données compris, pas sur du texte aveugle.

Aucun de ces quatre, seul, n'est un fossé. **Les quatre ensemble** définissent une catégorie :
*l'intégration de données souveraine et agentique*.

---

## 5. Anti-vision (les pièges à nommer)

- **« Un Zapier de plus »** : rester sur « plus de connecteurs, plus de nœuds » = concurrence frontale perdue d'avance.
- **L'IA gadget** : un chatbot collé sur le côté qui n'agit pas sur un modèle sémantique = démo, pas produit. L'IA doit *faire* et *réparer*, pas *bavarder*.
- **L'IA dans le chemin de la donnée sans garde-fous** : coût, latence, confidentialité, non-déterminisme. L'IA doit **construire et superviser** les pipelines, pas nécessairement traiter chaque ligne (sauf cas explicite et borné).
- **Le scope infini** : viser haut ≠ tout faire. Choisir **un** wedge (souveraineté + intention) et l'enfoncer.

---

## 6. Les graines à planter *maintenant* (pour ne pas hypothéquer la suite)

Décisions d'architecture à prendre tôt, sous peine de refonte douloureuse plus tard :

1. **Streaming, pas tout-en-mémoire** : le moteur matérialise aujourd'hui `Batch = Vec<Value>` en
   RAM (cf. [perf](03-performance.md)). Passer à un modèle **flux/chunks** conditionne le passage à
   l'échelle *et* les gros volumes de l'intégration « sérieuse ». À arbitrer avant que trop de code n'en dépende.
2. **Capturer le lignage dès aujourd'hui** : chaque exécution sait déjà quelles sources/colonnes
   elle touche. **Persister** ce lignage (au lieu de le jeter) amorce la couche sémantique (Pari C) sans coût IA.
3. **Une couche d'abstraction IA + évaluations** : isoler les appels modèle derrière une interface
   (fournisseur interchangeable : API Claude, modèle local souverain) avec jeux de tests/évals. Ne
   pas coder l'IA « en dur » dans l'UI.
4. **Un socle d'événements/observabilité** : temps, volume, statut par nœud — matière première des
   pipelines auto-réparants (Pari B) et de l'alerting proactif.
5. **Stabiliser le SDK connecteurs/plugins** et **débloquer les plugins `connector`** (accès réseau
   sandboxé) : condition du marketplace (Pari E).
6. **Ordonnanceur multi-instances** (`FOR UPDATE SKIP LOCKED`, déjà signalé [SC/ops](05-securite-approfondie.md)) :
   condition du passage à l'échelle horizontale et du mode cloud.
7. **Le canevas comme représentation, pas comme source unique de vérité** : pour que l'IA génère et
   modifie des pipelines (Pari A), le graphe doit être un artefact **sérialisable, différenciable,
   générable par machine** — ce qu'il est déjà (JSON versionné, hash SHA-256). Le préserver.

Aucune de ces graines n'est un « grand projet » isolé : ce sont des **inflexions** de ce qui existe.

---

## 7. Étoile polaire

> **« Décris ton intégration ; elle se construit, tourne, se répare et t'explique — chez toi,
> sous ton contrôle. »**

Tout le reste — connecteurs, nœuds, transformations — sert cette phrase. Le jour où un utilisateur
obtient un flux de données fiable *sans avoir dessiné un seul nœud*, mais peut ouvrir le canevas et
**tout comprendre en dix secondes**, la catégorie est gagnée.

---

## 8. Où concentrer l'énergie (si un seul pari)

Si je devais n'en garder qu'un pour **différencier** avant la PROD, ce serait le couple
**intention (A) + souveraineté (D)** : *« l'intégration de données que tu décris en français et qui
ne quitte jamais ton infrastructure »*. C'est réalisable sur le socle actuel, c'est un positionnement
que les géants cloud ne peuvent pas tenir, et c'est exactement l'ADN « fainéant + maîtrisé » du produit.

La couche sémantique (C) et l'auto-réparation (B) sont ce qui **rend le fossé infranchissable
ensuite**. La plateforme (E) est le **moteur de croissance** une fois la catégorie établie.

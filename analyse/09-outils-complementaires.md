# Outils complémentaires — « Ha, ça c'est pas mal »

> Idéation d'outils **adjacents** au cœur d'intégration : des briques qui font que l'utilisateur
> n'a plus besoin d'un *autre* logiciel à côté. Fil conducteur : chaque outil **réutilise ce qui
> existe déjà** (connexions, données qui transitent, canevas, exécutions, planification, webhooks,
> marque blanche) et pousse la plateforme vers un **atelier de données tout-en-un et souverain**.
>
> ⚠️ Toutes les idées ne sont pas bonnes — chaque entrée porte un **verdict** honnête :
> **⭐ Fort** (à faire) · **Bon** · **À cadrer** (utile mais périmètre à borner) · **Risque** (dérive/hors-ADN).
> Le tri final revient au produit ; l'objectif ici est d'ouvrir le champ.

---

## Famille 1 — Créer & posséder des données (pas seulement les déplacer)

Aujourd'hui l'outil *déplace* la donnée mais suppose qu'une destination existe déjà. Lever cette
dépendance est un gain de friction énorme — et c'est l'exemple de l'utilisateur.

| Outil | Ce que ça fait | Pourquoi ça colle | Verdict |
|---|---|---|---|
| **Data Store intégré** | Une base managée (PostgreSQL/SQLite déjà supportés) qu'on crée **en un clic** comme destination, sans installer ni configurer de serveur | Supprime le « mais où je mets mes données ? ». S'appuie sur les connecteurs + introspection existants | ⭐ Fort |
| **Concepteur de table visuel** | Créer base/table/colonnes/types/clés à la souris → génère le DDL et l'exécute via le connecteur | Introspection déjà là ; complète le Data Store | ⭐ Fort |
| **Import « fichier → table » assisté** | Déposer un CSV/Excel → détection auto des types → table créée + remplie | Effet « magique » immédiat ; réutilise parsers + connecteurs write | ⭐ Fort |
| **Éditeur de données type tableur** | Voir/filtrer/éditer les lignes d'une table (façon Airtable-lite) | Transforme la plateforme en lieu *de vie* de la donnée, pas juste de transit | Bon |

**Angle stratégique** : un « Data Store + tables » interne fait passer d'un *ETL* à un **atelier de
données**. À **positionner clairement comme un magasin léger** (pas un concurrent d'un vrai SGBD
d'entreprise) pour éviter la dérive.

---

## Famille 2 — Produire des documents & sorties (générateurs)

La donnée propre ne sert que si elle *ressort* sous une forme utile. Générer des livrables est une
extension naturelle.

| Outil | Ce que ça fait | Pourquoi ça colle | Verdict |
|---|---|---|---|
| **Générateur de documents PDF** (gabarit + données) | Modèle (HTML/mise en page) + lignes → PDF. Sortie d'un nœud ou export planifié | Données + templating (`{{...}}` existe déjà) ; s'envoie via les connecteurs mail | ⭐ Fort |
| **Générateur de factures** | Cas *spécialisé* du générateur PDF : numérotation, TVA, lignes, totaux | Concret, « vendeur » | **À cadrer** — la facturation légale (numéro séquentiel, mentions, TVA, archivage) est un domaine profond. Faire d'abord le **PDF générique**, puis un *modèle* facture, **pas** une suite de facturation |
| **Générateur de rapports/exports formatés** | Rapport périodique (PDF/Excel/HTML) construit sur les données ou les stats, envoyé par mail | Réutilise stats + planification + connecteurs mail | Bon |
| **Composeur d'emails / mailing** | Emails templatés en masse à partir d'un jeu de données | Connecteurs Gmail/Outlook/SMTP déjà là | Bon (attention anti-spam/opt-in) |
| **Étiquettes / QR / codes-barres** | Génération à partir de lignes (logistique, inventaire) | Cas industriel concret | À cadrer (niche) |

---

## Famille 3 — Observer & analyser (l'exemple « logs poussés »)

L'ops existe (historique, logs, stats) mais reste basique. C'est un terrain à fort « ha pas mal ».

| Outil | Ce que ça fait | Pourquoi ça colle | Verdict |
|---|---|---|---|
| **Explorateur de logs avancé & configurable** | Recherche plein-texte, facettes/filtres, colonnes personnalisables, **vues sauvegardées**, plage temporelle, export | Les logs JSONL par exécution existent déjà ; il « suffit » de l'UI d'exploration | ⭐ Fort |
| **Alertes sur requêtes de logs** | « préviens-moi si > 5 erreurs `timeout` en 10 min » à partir d'une vue sauvegardée | Réutilise le `notifier` (in-app/mail/webhook/Teams) | Bon |
| **Tableaux de bord personnalisables** | Widgets glissables sur les stats d'exécution **et** sur les données elles-mêmes | Les stats SQL existent ; devient un mini-BI intégré | **À cadrer** — utile, mais borner à des widgets simples (ne pas viser un Power BI) |
| **Console de requêtes (SQL/visuelle)** | Interroger une connexion en ad hoc, voir le résultat, l'épingler | Connexions + introspection déjà là ; adoré des profils data | Bon |
| **Profilage / qualité de données** | Profil auto d'une source : distributions, % de nuls, doublons, valeurs extrêmes | Amorce la couche qualité (lien avec l'auto-réparation de la [feuille de route](08-feuille-de-route.md)) | Bon |
| **Moniteur de fraîcheur (SLA de données)** | « telle table n'a pas été mise à jour depuis 26 h » | Réutilise lignage + planification | Bon |

---

## Famille 4 — Faire entrer la donnée sans coder (intake)

Alimenter un pipeline sans construire d'API est un manque courant.

| Outil | Ce que ça fait | Pourquoi ça colle | Verdict |
|---|---|---|---|
| **Constructeur de formulaires** | Créer un formulaire web → à la soumission, déclenche un pipeline | Un formulaire n'est qu'une **UI par-dessus un webhook** (déjà là). Effet « pas mal » garanti | ⭐ Fort |
| **Portail / mini-page de données** | Exposer le résultat d'un pipeline comme page/tableau partageable (lecture, filtres) | Publication + RBAC + marque blanche existants ; « Retool-lite » | Bon |
| **Boîte de dépôt de fichiers** | Zone de drop (ou email dédié) → déclenche l'ingestion | Réutilise file/connector triggers | Bon |

---

## Famille 5 — Composer, réutiliser, accélérer

| Outil | Ce que ça fait | Pourquoi ça colle | Verdict |
|---|---|---|---|
| **Galerie de recettes** | Pipelines prêts à l'emploi en un clic | Déjà recommandé ([doc 06 §2.4](06-fonctionnalites-evolution.md)) ; export/import existants | ⭐ Fort |
| **Sous-pipelines réutilisables (fonctions)** | Bloc paramétrable réutilisé partout (« nettoyer une adresse ») | `pipeline/call` existe déjà — en faire une vraie bibliothèque | Bon |
| **Calendrier visuel des planifications** | Voir toutes les exécutions planifiées sur un calendrier, détecter les chevauchements | Les triggers cron/once existent ; pure valeur UX | Bon |
| **Orchestration entre pipelines** | « quand A réussit, lance B » (dépendances/chaînage) | Étend l'ordonnanceur ; utile dès qu'il y a plusieurs flux | À cadrer |

---

## Famille 6 — Utilitaires « quality of life » (petits, mais qui font sourire)

| Outil | Ce que ça fait | Verdict |
|---|---|---|
| **Convertisseur de formats one-shot** | CSV ↔ JSON ↔ Excel sans construire de pipeline, à la volée | Bon (réutilise les parsers) |
| **Générateur de données de test / mock** | Créer un jeu de données réaliste pour tester un flux | Bon |
| **Nettoyeur interactif (façon OpenRefine)** | Suggestions de normalisation (casse, doublons, formats) en interactif | À cadrer (fort effet, mais chantier) |
| **Diff de données** | Comparer deux sources / deux exécutions | Bon (utile au debug) |
| **Anonymiseur / masquage RGPD** | Masquer/pseudonymiser des colonnes sensibles | ⭐ Fort — **renforce directement l'angle souverain** (D) |

---

## Famille 7 — Gouvernance & conformité (aligné souveraineté)

| Outil | Ce que ça fait | Verdict |
|---|---|---|
| **Catalogue de données** | Inventaire des sources/tables connues, cherchable | Bon — prolonge la couche sémantique de la [vision](07-vision-strategique.md) |
| **Glossaire métier** | Définir « client », « CA »… et les relier aux données | À cadrer |
| **Rapports de conformité / registre d'accès** | Export RGPD, qui accède à quoi (l'audit existe déjà) | Bon — argument on-prem/entreprise |

---

## Le tri : les « ha, ça c'est pas mal » à retenir en priorité

Si je devais garder une poignée d'outils au **meilleur rapport effet/effort**, alignés ADN
« fainéant + souverain + tout-en-un » :

1. **Data Store + concepteur de table + import fichier→table** *(Famille 1)* — supprime la
   dépendance à une base externe ; c'est l'idée de l'utilisateur, et elle est excellente.
2. **Constructeur de formulaires** *(Famille 4)* — de la donnée qui entre sans coder ; c'est juste
   une UI sur un webhook existant, donc **coût faible, effet fort**.
3. **Explorateur de logs avancé & configurable** *(Famille 3)* — l'autre exemple de l'utilisateur ;
   les logs existent déjà, il manque l'exploration.
4. **Générateur de documents PDF** *(Famille 2)* — un livrable concret ; la facture devient un
   *modèle*, pas un produit à part.
5. **Galerie de recettes** *(Famille 5)* — démarrage sans effort.
6. **Anonymiseur RGPD** *(Famille 6)* — petit outil, gros signal sur l'axe souverain.

## Ce que je déconseille (ou cadrerais fermement)

- **Suite de facturation complète** : domaine légal profond (séquençage, TVA, archivage probant) —
  rester au **PDF générique + modèle facture**, sinon dérive hors-ADN.
- **BI complet / Power BI-like** : viser des **tableaux de bord simples**, pas un moteur analytique.
- **Data Store présenté comme un SGBD d'entreprise** : le positionner **magasin léger**, sinon
  attentes ingérables (HA, sauvegardes, montée en charge).

---

## Comment ça compose avec le reste

Ces outils ne sont pas des à-côtés : ils **densifient le même socle**. Un formulaire alimente un
pipeline ; le pipeline écrit dans le Data Store ; l'explorateur de logs surveille le run ; le
générateur PDF produit le livrable ; l'anonymiseur garde le tout conforme — **sans jamais sortir de
la plateforme ni de l'infrastructure du client**. C'est précisément la promesse « atelier de
données souverain » de la [vision](07-vision-strategique.md) : chaque outil ajouté est une raison
de plus de **ne pas avoir besoin d'autre chose**.

---

# Deuxième vague d'idées

> Territoires nouveaux : IA appliquée, qualité/rapprochement de données, référentiels métier,
> humain-dans-la-boucle, messagerie, et quelques pistes **agro-industrielles** (contexte supply
> chain / production). Même discipline de verdict.

## Famille 8 — IA appliquée (au-delà de la génération de pipelines)

La [feuille de route](08-feuille-de-route.md) utilise l'IA pour *construire* (A) et *réparer* (B).
Ces outils l'appliquent **à la donnée elle-même**, dans des cas bornés et à valeur immédiate.

| Outil | Ce que ça fait | Pourquoi ça colle | Verdict |
|---|---|---|---|
| **Extraction IA de documents (entrants)** | PDF/photo/scan (factures reçues, bons de livraison, tickets) → **données structurées** | L'inverse du générateur PDF ; débloque l'intégration de sources non structurées | ⭐ Fort |
| **« Parle à tes données »** | Poser une question en français → requête + réponse/tableau sur une connexion | Réutilise introspection + connecteurs ; effet démo fort | Bon (borner : lecture seule, requête montrée) |
| **Classification / catégorisation auto** | Ranger des lignes (emails, tickets, produits) par catégorie apprise | Cas métier fréquent ; nœud IA | Bon |
| **Enrichissement IA** | Compléter une donnée (secteur d'activité d'une société, catégorie produit, sentiment) | Valeur perçue immédiate | À cadrer (qualité/coût à surveiller) |
| **Rapport en langage naturel** | « Raconte-moi ce qui s'est passé cette semaine » sur les exécutions/données | Réutilise stats + IA | Bon |
| **Détection d'anomalies** | Repérer une valeur/volume aberrant dans un flux et alerter | Prolonge l'auto-réparation (B) | À cadrer |

## Famille 9 — Qualité & rapprochement de données

Le nerf de la guerre de l'intégration « propre ». Très concret, très « ha pas mal ».

| Outil | Ce que ça fait | Pourquoi ça colle | Verdict |
|---|---|---|---|
| **Validation par référentiels métier** | Vérifier/normaliser SIREN·SIRET, TVA intracom, IBAN, email, code postal | Ultra-concret en contexte FR/B2B ; nœud de validation | ⭐ Fort |
| **Rapprochement d'entités (fuzzy matching)** | Fusionner des doublons « approchants » entre sources (CRM, fournisseurs) | Manque classique des ETL simples ; forte valeur | ⭐ Fort |
| **Géocodage / normalisation d'adresses** | Adresse libre → adresse normalisée + coordonnées | Réutilisable partout (logistique, clients) | Bon |
| **Règles de qualité réutilisables** | Bibliothèque de contrôles (« pas de null sur `email` », « prix > 0 ») appliqués et suivis | Amorce un score de qualité par source | Bon |

## Famille 10 — Humain dans la boucle & messagerie

| Outil | Ce que ça fait | Pourquoi ça colle | Verdict |
|---|---|---|---|
| **Étapes d'approbation** | Le pipeline se met en pause, demande une validation humaine (mail/Teams/UI), puis reprend | Debug pas-à-pas + checkpoints existent déjà ; ouvre les workflows métier (validation d'un envoi, d'un paiement) | ⭐ Fort |
| **Commandes Slack/Teams** | « /lancer rapport-ventes » depuis le chat déclenche un pipeline | Webhooks + connecteurs Teams/Discord/Telegram déjà là | Bon |
| **Digest / newsletter automatique** | Résumé périodique poussé par mail/chat | Réutilise mailing + planification | Bon |
| **Envoi SMS / WhatsApp** | Alertes ou notifications transactionnelles | Complète les canaux existants | À cadrer (coût/opérateur) |

## Famille 11 — Environnements & power-user

| Outil | Ce que ça fait | Pourquoi ça colle | Verdict |
|---|---|---|---|
| **Environnements dev / prod + promotion** | Jeux de variables par env, promouvoir une version testée en prod | Variables `{{var.*}}` + versions immuables déjà là | ⭐ Fort |
| **Bac à sable / mode test** | Exécuter un flux sur données fictives sans effet réel | Exécution partielle + mock data | Bon |
| **Branches & revue de pipeline** | Modifier une copie, comparer, « fusionner » (façon git) | Versions hashées existent ; ajoute diff + branches | À cadrer |
| **Clés API par pipeline + doc auto** | Chaque pipeline publié expose une clé et une doc d'API générée | Publication webhook existe ; à enrichir | Bon |

## Famille 12 — Pistes agro-industrielles / supply chain *(contexte métier)*

Idées à plus fort ancrage sectoriel — à valider selon le marché visé.

| Outil | Ce que ça fait | Verdict |
|---|---|---|
| **Connecteur/outil EDI** | Échange B2B normalisé (EDIFACT/X12 : commandes, factures, avis d'expédition) avec les partenaires (distributeurs, fournisseurs) | ⭐ Fort *si cible industrie/retail* — vrai différenciateur, mais chantier |
| **Connecteurs ERP** | SAP, Sage, etc. (données de production, stocks, achats) | À cadrer (effort élevé, forte valeur) |
| **Traçabilité / passeport produit** | Suivre une donnée/lot de bout en bout (lien avec le lignage) | Bon (prolonge la couche sémantique) |
| **Ingestion capteurs / IoT** | Flux de mesures (production, chaîne du froid) → stockage + alertes seuils | À cadrer (temps réel = dépend du streaming) |

---

## Les nouveaux « ha, ça c'est pas mal » de cette vague

1. **Extraction IA de documents entrants** — enfin intégrer factures/BL reçus sans re-saisie.
2. **Validation par référentiels (SIREN/TVA/IBAN…) + rapprochement flou** — la qualité de données qui fait gagner un temps fou.
3. **Étapes d'approbation (human-in-the-loop)** — ouvre les vrais workflows métier, presque gratuit sur le socle debug/checkpoints.
4. **Environnements dev/prod + promotion** — le réflexe « pro » attendu dès qu'on met en PROD.
5. **EDI** — si la cible est l'industrie/la distribution, c'est un aimant à clients (à cadrer car conséquent).

## À déconseiller / cadrer dans cette vague

- **ERP complet / EDI généralisé d'emblée** : chantiers lourds — commencer par **un** format/partenaire pilote.
- **IoT temps réel** : dépend du passage au **streaming** ; ne pas promettre avant ce socle.
- **« Parle à tes données » en écriture** : garder en **lecture seule**, requête toujours montrée et validée (sécurité + confiance).

---

# Sélection retenue par l'utilisateur (à instruire)

L'utilisateur a validé un premier lot à instruire en priorité :

1. **Rapprochement d'entités (fuzzy matching)** — cf. [Famille 9](#famille-9--qualité--rapprochement-de-données). Retenu.
2. **Étapes d'approbation (human-in-the-loop)** — cf. [Famille 10](#famille-10--humain-dans-la-boucle--messagerie). Retenu.
3. **EDI** — cf. [Famille 12](#famille-12--pistes-agro-industrielles--supply-chain-contexte-métier). Retenu (chantier à cadrer : un format/partenaire pilote d'abord).
4. **Comparateur de sources (réconciliation)** — *nouvelle idée*, développée ci-dessous.
5. **Générateur d'exécutable téléchargeable** — *nouvelle idée*, développée ci-dessous.

---

## ⭐ Outil A — Comparateur de sources / réconciliation

**Idée** : vérifier si **deux sources sont identiques** (et sinon, en quoi elles diffèrent).

**Cas d'usage concrets**
- Valider une **migration** (ancienne base vs nouvelle) ou une **synchronisation** (la copie est-elle fidèle ?).
- **Réconciliation** métier : deux systèmes censés s'accorder (ERP vs entrepôt, commandes vs facturation).
- Contrôle de **non-régression** d'un pipeline (sortie d'hier vs aujourd'hui).

**Modes de comparaison (du plus léger au plus fin)**
1. **Comptage** : même nombre de lignes ? (instantané).
2. **Empreinte globale** : hash de l'ensemble → identique / différent (rapide, binaire).
3. **Diff par clé** : à partir d'une clé, classer chaque ligne en **présente à gauche seulement / à droite seulement / présente des deux côtés mais différente / identique**.
4. **Diff colonne par colonne** sur les lignes qui diffèrent (quelle valeur a changé).

**Tolérances** (essentiel pour être utile) : ignorer casse/espaces, arrondir les nombres,
normaliser les dates, ignorer certaines colonnes. En option, mode **flou** — réutilise directement
le moteur de **rapprochement d'entités (idée n°1)** : réconciliation exacte *ou* approchante.

**Sortie** : un **rapport de réconciliation** (compteurs + échantillons des écarts), consultable,
exportable (PDF via le générateur, cf. Famille 2), et **routable** vers une notification/approbation.

**Pourquoi ça colle** : lit deux sources via les connecteurs + introspection existants ; partage la
tech du fuzzy matching ; sert aussi à **prouver que la plateforme elle-même synchronise bien**.

**À cadrer** : la comparaison exhaustive de gros volumes suppose du hachage + tri/bucketing par clé
→ pointe vers le **streaming** ([perf](03-performance.md)). Pour la v1, borner à des volumes
raisonnables ou échantillonner (en l'annonçant clairement).

**Verdict : ⭐ Fort.** Forme possible : un **nœud « comparer »** (deux entrées `left`/`right`, comme
`join`) **et/ou** un outil dédié « réconciliation » lançable hors pipeline.

---

## ⭐⭐ Outil B — Générateur d'exécutable téléchargeable

**Idée** : transformer un flux en **exécutable autonome téléchargeable**, qui tourne **n'importe où
sans la plateforme** (serveur, poste, machine coupée du réseau, périphérie).

C'est potentiellement une **fonctionnalité signature** : elle matérialise la promesse souveraine
(« votre intégration vous appartient, portable, hors ligne, pour toujours »), et **quasiment aucun
concurrent SaaS ne peut l'offrir** — ils vous gardent captif. Le socle **Rust/WASM** la rend
réaliste : le graphe est déjà un **JSON sérialisable/versionné**, et le moteur sait déjà l'exécuter.

**Spectre de livrables (du pragmatique au spectaculaire)** — je recommande de livrer par étapes :

| Palier | Livrable | Effort | Remarque |
|---|---|---|---|
| P1 | **« Run package »** : dossier = binaire moteur + `pipeline.json` + modèle `.env` + `run.sh/.bat` | Faible | Réutilise le moteur *tel quel* (il charge un template et l'exécute). Le plus rapide à sortir |
| P2 | **CLI runner générique** : un binaire `integrateur-run pipeline.json` | Faible-Moyen | Les pipelines restent des *données* → pas de compilation par flux. Pragmatique et robuste |
| P3 | **Image Docker générée** | Moyen | Idéal pour déployer sur un serveur / cron d'entreprise |
| P4 | **Module WASM portable** | Moyen | Tourne dans n'importe quel runtime WASM → portabilité + bac à sable maximum |
| P5 | **Binaire dédié compilé** (moteur + flux embarqué, connecteurs *feature-gated*) | Élevé | Le plus « sexy » (un seul fichier par OS), mais cross-compilation + build par flux |

**Les vraies questions de conception (à trancher tôt)**
- **Secrets/credentials** : ⚠️ ne **jamais** figer les secrets en clair dans l'exécutable. Les
  fournir au **runtime** (variables d'env, fichier `.env`, coffre, ou paquet chiffré + clé passée
  au lancement). C'est le point le plus sensible — recoupe l'idée de **coffre à secrets** et
  [S11/SA1](05-securite-approfondie.md).
- **Connecteurs embarqués** : tout inclure = gros binaire ; n'embarquer que **ceux utilisés par le
  flux** (compilation conditionnelle) — recoupe la réduction de surface [perf/supply-chain](05-securite-approfondie.md).
- **Sous-pipelines & plugins** : les inclure dans le paquet (le graphe les référence déjà).
- **Exécution unique vs planifiée** : par défaut « run once » (l'utilisateur le branche sur *son*
  cron) ; option `--watch`/planifié plus tard.
- **Observabilité** : hors plateforme, on perd le suivi central → écrire les **logs JSONL en local**
  (déjà le format du moteur) et, en option, un rappel (callback) vers la plateforme si connectée.
- **Cross-plateforme** : Rust compile bien pour Windows/Linux/macOS ; le **WASM (P4)** offre l'option
  « un seul artefact portable ».

**Pourquoi ça colle** : c'est l'aboutissement direct du **Pari D (souveraineté)** de la
[feuille de route](08-feuille-de-route.md) — à y rattacher comme jalon (proche de **D3, moteur
embarqué**). Le moteur autonome + Tauri + graphe JSON versionné = les briques sont là.

**Verdict : ⭐⭐ Fort et différenciant.** Démarrer par **P1/P2** (valeur immédiate, faible risque),
viser **P4 (WASM)** pour la portabilité, garder **P5** comme vitrine.

> Note transverse : ces deux outils **se renforcent** — on peut générer un exécutable dont le seul
> rôle est de **réconcilier deux sources** en autonomie sur un site distant, puis remonter le
> rapport. Réconciliation + portabilité = un usage « contrôle de terrain » très concret.

# Évaluation UX — 30 août 2026

Seconde évaluation complète, après la refonte en 4 phases de `ux-analyse.md` et les
retours de test 01 à 06. Méthode : parcours de l'application réelle (stack locale,
navigateur headless) avec un jeu de données réaliste — 1 organisation, 2 workspaces,
3 projets, 3 pipelines, 2 connexions, 6 exécutions, 1 planification — puis capture et
lecture de chaque écran : connexion, Studio (accueil, éditeur, configuration),
Supervision (exécutions, logs, planification, statistiques), Administration
(organisation, connexions, plugins, journal, paramètres), profil, palette Ctrl+K.

Les corrections décrites ci-dessous sont **appliquées et vérifiées en navigateur**
(14 assertions, 0 erreur de page). Ce qui reste est listé en fin de document.

---

## 1. Ce qui va bien

Inutile de refaire ce qui fonctionne :

- **La navigation par intention** (Studio / Supervision / Administration) est lisible ;
  on sait toujours dans quel espace on se trouve.
- **L'éditeur** : canvas, bibliothèque par catégories, aimantation à la grille,
  undo/redo, onglets de pipelines ouverts persistés — l'ensemble est cohérent.
- **La page Paramètres** : libellés en français, description de chaque réglage, clé
  technique visible, origine de la valeur (héritée / surchargée). Rare et précieux.
- **Le thème sombre** par remap de variables (aucun `dark:` dans les vues) : léger à
  maintenir et cohérent.
- **La planification** : « Chaque lundi, mercredi à 07:00 » se lit sans effort.

## 2. Constats et corrections

### 2.1 Vocabulaire à deux voix — corrigé

L'application parlait de **template** dans le Studio et la palette, de **pipeline**
partout ailleurs (navigation, exécutions, logs, statistiques) — et l'utilisateur, lui,
dit « pipeline ». Un même objet portait deux noms selon l'écran.

→ L'interface dit désormais **pipeline** partout (fr et en). Le mot `template` reste
dans le code, l'API et la base : c'est le modèle de données, pas le vocabulaire métier.

### 2.2 Valeurs techniques brutes affichées — corrigé

Les listes affichaient les valeurs de la base telles quelles : `error`, `manual`,
`both`, `7d`. Compréhensible pour qui a écrit le schéma, opaque pour les autres.

→ Nouveau module `lib/labels.ts` : `Échec`, `Manuel`, `Lecture et écriture`,
`7 jours`… appliqué aux exécutions (liste, filtres, détail), aux statistiques
(légende du donut, périodes), aux logs, aux connexions et aux déclencheurs.
Repli volontaire sur la valeur brute si elle est inconnue : un nouveau statut côté
serveur reste lisible au lieu de disparaître.

### 2.3 Aucune validation avant exécution — corrigé (fonctionnalité)

Le constat le plus coûteux. Un nœud auquel il manque un champ requis ne se signalait
qu'**à l'exécution** : on lance, on attend, ça échoue avec
`transform/filter : config.condition requise`. C'est exactement ce qui s'est produit
pendant cette évaluation — 6 exécutions sur 6 perdues sur un pipeline mal configuré.

→ Validation dans l'éditeur (`lib/editor/validate.ts`), calquée sur ce que le moteur
exige réellement (`nodes.rs`, `transform.rs`, `connectors.rs`) :

- **pastille rouge** sur le nœud fautif, directement sur le canvas ;
- **onglet « Problèmes (n) »** dans le tiroir bas — affiché seulement s'il y a quelque
  chose à dire ; un clic sélectionne le nœud et ouvre sa configuration ;
- **confirmation avant de lancer** quand un problème bloquant subsiste, avec le nom du
  nœud et la nature du manque. On peut passer outre : la validation conseille, elle
  n'interdit pas.

Deux familles de règles : les champs requis par type de nœud (condition, chemin, code,
clés de jointure…) et le câblage (nœud sans entrée branchée, sortie inutilisée).
Volontairement conservatrices — mieux vaut manquer un problème que crier au loup.

### 2.4 L'accueil du Studio ne guidait pas — corrigé

- Le projet ouvert par défaut était **le premier de la liste**, souvent un projet vide :
  on arrivait sur « Aucun pipeline dans ce projet ». → le dernier projet consulté est
  mémorisé par workspace.
- **Deux boutons « Nouveau projet »** en permanence (le `+` du titre et un bouton
  primaire en bas). → le bouton primaire ne s'affiche plus que quand il n'existe aucun
  projet, là où il sert vraiment ; le `+` a gagné une étiquette accessible.
- La colonne des projets ne disait pas **combien de pipelines** chacun contient. → ajouté.
- L'état vide était un cul-de-sac. → il propose maintenant de créer un pipeline.

### 2.5 Exécutions : il fallait cliquer pour savoir ce qui avait cassé — corrigé

La liste montrait `error` sans plus. → le **message d'erreur apparaît dans la ligne**
(tronqué, complet en infobulle), et un **filtre par pipeline** complète les filtres
statut / déclencheur.

### 2.6 Éléments superflus — retirés

- Le champ **« Message de version (optionnel) »** occupait la barre d'outils en
  permanence alors qu'il ne sert qu'à l'enregistrement : il n'apparaît plus que
  lorsqu'il y a des modifications à décrire.
- Le bloc **OAuth** de la page Connexions (5 boutons de fournisseurs) était déplié en
  permanence pour un usage ponctuel : replié derrière son titre.

### 2.7 Paramètres : du JSON à taper à la main — corrigé

Il fallait saisir `true`, `"info"` ou `"stop"` avec les guillemets. → case à cocher
pour les booléens, liste déroulante pour les énumérations, champ numérique pour les
nombres. La saisie libre reste pour le reste.

### 2.8 Nœuds muets sur le canvas — corrigé

Seuls 8 types de nœuds résumaient leur configuration ; un « Filtrer » n'affichait rien,
il fallait l'ouvrir pour savoir ce qu'il filtrait. → résumés ajoutés pour le filtre, le
tri, l'agrégation, if/else, switch, for-each et les fichiers.

---

## 3. Ce qui reste

Par ordre de valeur décroissante, non fait dans ce lot :

1. **Dédoublement configuration / inspecteur.** Sélectionner un nœud ouvre sa
   configuration en bas *et* change le panneau de droite (Variables, Dépendances,
   Information, Test…). Le panneau droit contient même un bouton « Configurer (en bas) »
   qui pointe vers l'autre panneau : symptôme d'une frontière mal placée. Une refonte
   (tout dans un seul panneau à onglets) demande une vraie décision de design.
2. **Bibliothèque de nœuds non repliable** : 200 px pris en permanence, y compris quand
   on ne fait que lire un pipeline.
3. **Pas de nom de projet dans l'en-tête de l'éditeur** — on sait quel pipeline, pas où
   il vit.
4. **Connexions** : ni « utilisée par N pipelines », ni date du dernier test réussi.
   L'information existe côté base, elle n'est pas remontée.
5. **Relancer une exécution depuis la liste** (aujourd'hui : uniquement dans le détail).
6. **Rail d'espaces** : trois icônes sans libellé visible ; l'infobulle ne suffit pas à
   un nouvel arrivant.
7. **Actions minuscules** dans les tableaux (planification : `✎`, `✕` de 12 px).

---

## 4. Vérification

Lot vérifié en navigateur réel — 14/14 assertions vertes, 0 erreur de page :
vocabulaire, compteurs et mémorisation du projet, état vide actionnable, pastille de
problème, onglet Problèmes, confirmation avant lancement, champ de version masqué,
libellés français des statuts et déclencheurs, erreur en ligne, filtre par pipeline,
bloc OAuth replié. `svelte-check` : 368 fichiers, 0 erreur, 0 avertissement.
Parité i18n fr/en maintenue.

Le bouton enregistrer, je le voulais pour le templates complet, pas pour le noeud seulement, et que les sauvegarde sois comparer selon leur hashage pour savoir si il faut saugarder.

Je veux pouvoir copier coller un noeuds dans le meme template ou dans un autre

Je veux pouvoir visualisé les variables d'entrée et sortie d'un noeud et leur type.
Si des colonnes sont rajouter après la création du noeuds alors il n'ai pas prix en compte.
L'intégration de données est sensé être imuable, un futur développement pourras permettre d'être d'être laxiste.

Pouvoir voir le nom de la table en petit sous le titre du noeuds, idem pour les autre connexion.

Pouvoir choisir les colonnes à lire.
Pouvoir choisoir les données d'entrée.

La fenêtre de configuration de noeud est trop petite, la placer en bas eavec les onglets (console données execution récente)

Garder la fenetre a droite pour rajouter ces onglet:
Un oglet de "variable".
Choisir si c'est une constante ou une variable d'entrée (lors de l'apelle du template) et si c'est un paramètre de sortie.
Un onglet de "dépendance", qui affiche de quoi il dépend (connexion), qui de qui il dépend (qui l'apelle).
Une page "Information": (Date de création, par qui, les date des différente version, par qui, dernère date de modification, par qui, hash, etc)
Page "planafication", une tache de planification qui permet de planifier la tache et de voir ces planification.
Une page "logs"
Une execution de noeud ou de template créer des logs, visible et téléchargeable.
et un onglet "test", qui permet de tester les connexion si il réponde, le retour (si des colonnes ou été ajouter ou supprimer).
Demander si on test le lancement du flux avec les vraie données ou un jeu de test, demander si on on peux lire et écrire dans les connexion.
Et un lancement de testes génèrera plus de logs qu'une execution ordinnaire pour avoir un maximum d'information possible.
Les quantité d'inforation générer dans le logs peuvent être choisie.

Créer une nouvelle page qui permet de facilement visualisé les logs.
Les logs seront sous forme d'arborescence.
La racine qui montre chaque execution de noeurd et leur état, puis chaque noeuds peux être dérouler pour avoir de plus en plus d'information.
exemple grossier.
> POST HTTPS API
> > ENVOIE
> > > BODY
> > > ...
> > REPONSE
> > > TAILLE
> > > TEMPS


Le fais de pouvoir créer un type de planification sois plus visible et pouvoir voir la liste des type de planification.

Il faudrauit que la page des execution soit en temps réel, savoir se qui est en cours de lancement et fini d'etre executer

retirer de la liste de création de type de planifaction.

Il y a quelque police qui sont trop petite, notament le texte dans la fentre qui contient tout les type de noeud, l'entete du site.
Je pense qu'il faut que tu augment tout les petite police du site et que tu l'adapte en concéquence.
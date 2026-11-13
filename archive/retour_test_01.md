# UX

Le nom de l'outils de BorderFlow

## template

Lors de l'édition de template je veux une grille en fond, de plus je veux que les noeuds s'adaptes à cette grille.

Sur la gauche il y a tout les noeud qui représente une connexion. je veux plutot qu'il y est qu'un noeud qui represente une connexion et ensuite j'édite se noeud pour savoir quelle type de connxion je souhaite.

Sur le noeud je voudrais que lorsque  j'ajoute un noeuds, un logo visuel indique ça fonctionnalité.

Si c'est un noeud de connexion, placer le logo de la connexion à laquel il est lier (PostgreSQL, Gmail, etc)

Lorsque je quite un pipeline une boite de dialogue me demande si je veux garder en brouillon en local la sauvegarde.
Par défaut oui et ne plus demander et mêtre l'onglet dans une couleur spéciale ou placer un icone pour indiquer que cela est un brouillon.
Et lors de l'actualisation de la page ou ça suppression demander si il veulent vraiment partir car il y a des modif en cour qui vont etre supprimer

Je voudrais pouvoir assigner un logo personnalisé pour chaque organisation, et une couleur pour chaque workspace

Si l'importation d'un template en json n'as par fonctionné, afficher un message d'erreur

Je veux que la suppression d'un pipeline doit etre confirmer dans une fentre de confirmation.

Que les selecteur d'organisation et workspace soit toujour en haut a gauche sur toutes les pages.

Pouvoir publier un templates, ce qui permet de le rendre accessible pour le lancer depuis une API.

Si un template est publier, mettre une icon ou une couleur spéciale.

Un template ne peux pas etre supprimer si il est publier ou dépendant de ceratin pipeline.
Idem pour les projet, workspace, et organisation. Si des sous élément on une activité il ne peuvent pas être supprimer.

## notification
La bulle de notification ne s'ouvre pas correctement.

# Fonctionnalité

Je ne sais pas si cela est implémenté, mais je veux pouvoir lancer l'execution d'un pipeline avec des paramètre a partir d'un appelle http POST.
exemple "https://monapp/mon_pipeline"

Pouvoir ajouter un template dans un template.

Je veux que sur la page d'execution, si je clique sur un pipeline qui à été executé, partir sur une page qui me permet de voir les log avec le pipeline en visualel pour mieux comprendre le déroulement de l'execution.

Planification.
Pouvoir créer un type de planification.
On créer d'abord un type de planification nous même, puis on peux utilisé ce type de planification.
Créer uine page qui permet de créer des type de planification facilement.
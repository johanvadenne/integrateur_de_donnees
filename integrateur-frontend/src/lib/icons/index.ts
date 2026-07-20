/**
 * Icônes SVG de l'application (retour test : remplacent les emojis).
 * Style trait (Feather-like), `currentColor` → héritent de la couleur du
 * texte et suivent le thème. Fichiers dans `svg/`, chargés en chaîne.
 */

const files = import.meta.glob('./svg/*.svg', {
	query: '?raw',
	import: 'default',
	eager: true
}) as Record<string, string>;

const byName: Record<string, string> = {};
for (const [path, svg] of Object.entries(files)) {
	const name = path.replace('./svg/', '').replace('.svg', '');
	byName[name] = svg;
}

/** SVG (chaîne) d'une icône par nom de fichier, ou undefined. */
export function icon(name: string | undefined): string | undefined {
	return name ? byName[name] : undefined;
}

/** Icône par défaut d'une catégorie de nœud (repli si le type n'en a pas). */
const CATEGORY_ICONS: Record<string, string> = {
	source: 'corner-down',
	control: 'branch',
	transform: 'shuffle',
	parser: 'braces',
	script: 'terminal',
	destination: 'save'
};

export function categoryIcon(category: string): string | undefined {
	return byName[CATEGORY_ICONS[category] ?? 'plug'];
}

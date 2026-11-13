import { writable } from 'svelte/store';

/** Id du nœud cible en mode liaison clavier (surlignage). */
export const linkTargetId = writable<string | null>(null);

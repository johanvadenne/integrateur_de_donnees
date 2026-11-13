import { writable } from 'svelte/store';

/** Id du nœud source du presse-papiers module (badge « à coller »). */
export const clipboardSourceId = writable<string | null>(null);

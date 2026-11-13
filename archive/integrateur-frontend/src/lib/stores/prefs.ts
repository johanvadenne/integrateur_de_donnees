/**
 * Préférences d'affichage locales (retour test) : persistées par navigateur.
 */

import { writable } from 'svelte/store';

/** Teinte de fond subtile aux couleurs du workspace (désactivable). */
const initialTint =
	typeof localStorage !== 'undefined' ? localStorage.getItem('ws_tint') !== 'off' : true;

export const wsTint = writable<boolean>(initialTint);

wsTint.subscribe((enabled) => {
	if (typeof localStorage !== 'undefined') {
		localStorage.setItem('ws_tint', enabled ? 'on' : 'off');
	}
});

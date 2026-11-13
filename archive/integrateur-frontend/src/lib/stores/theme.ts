/**
 * Thème clair/sombre (T-109). Ordre de résolution : choix explicite (localStorage)
 * > préférence du compte (au login) > préférence système. Appliqué via l'attribut
 * `data-theme` sur <html> (voir app.css).
 *
 * La persistance localStorage n'a lieu que sur choix EXPLICITE (toggle) : sinon
 * la valeur par défaut serait écrite dès l'init et la préférence du compte ne
 * pourrait jamais s'appliquer sur un nouvel appareil.
 */
import { writable } from 'svelte/store';

import { api } from '$lib/api/client';

export type Theme = 'light' | 'dark';

function stored(): Theme | null {
	if (typeof localStorage === 'undefined') return null;
	const value = localStorage.getItem('theme');
	return value === 'light' || value === 'dark' ? value : null;
}

function systemPref(): Theme {
	if (typeof matchMedia !== 'undefined' && matchMedia('(prefers-color-scheme: dark)').matches) {
		return 'dark';
	}
	return 'light';
}

function initial(): Theme {
	return stored() ?? systemPref();
}

export const theme = writable<Theme>(initial());

function apply(value: Theme) {
	if (typeof document !== 'undefined') {
		document.documentElement.setAttribute('data-theme', value);
	}
}

// Applique au DOM à chaque changement (sans toucher localStorage).
theme.subscribe(apply);

/** À appeler tôt (layout racine) : pose le thème initial sur <html>. */
export function initTheme() {
	apply(initial());
}

/** Bascule, persiste le choix (local + compte). */
export function toggleTheme() {
	theme.update((current) => {
		const next: Theme = current === 'dark' ? 'light' : 'dark';
		if (typeof localStorage !== 'undefined') localStorage.setItem('theme', next);
		api.put('/api/users/me', { theme: next }).catch(() => {});
		return next;
	});
}

/** Aligne sur la préférence du compte au login, sauf choix explicite sur cet appareil. */
export function syncThemeFromAccount(accountTheme: Theme | undefined) {
	if (stored()) return;
	if (accountTheme === 'light' || accountTheme === 'dark') theme.set(accountTheme);
}

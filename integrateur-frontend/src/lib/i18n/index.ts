/**
 * i18n minimal (T-081) : fichiers JSON par langue, store de langue courante,
 * fonction réactive `t('clé')`, fallback anglais si clé manquante.
 */
import { derived, writable } from 'svelte/store';

import en from './en.json';
import fr from './fr.json';

export type Locale = 'fr' | 'en';

const dictionaries: Record<Locale, Record<string, string>> = { fr, en };

const stored = typeof localStorage !== 'undefined' ? localStorage.getItem('locale') : null;
const initial: Locale = stored === 'en' || stored === 'fr' ? stored : 'fr';

export const locale = writable<Locale>(initial);

locale.subscribe((value) => {
	if (typeof localStorage !== 'undefined') localStorage.setItem('locale', value);
});

/** Store dérivé : `$t('app.title')` dans les composants. */
export const t = derived(
	locale,
	($locale) =>
		(key: string): string =>
			dictionaries[$locale][key] ?? dictionaries.en[key] ?? key
);

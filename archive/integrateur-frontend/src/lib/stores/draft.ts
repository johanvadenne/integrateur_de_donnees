/**
 * Brouillons d'édition (refonte UX phase 1) : le travail en cours est
 * autosauvegardé en local ; « Publier » crée la version immuable côté serveur.
 */

import { writable } from 'svelte/store';

export interface Draft {
	graph: unknown;
	savedAt: number;
	/** Version publiée sur laquelle le brouillon est basé */
	baseVersion: number;
}

function key(templateId: string): string {
	return `draft:${templateId}`;
}

/** Ids des templates ayant un brouillon local — badge ● sur les onglets. */
export const draftIds = writable<Set<string>>(scanDrafts());

function scanDrafts(): Set<string> {
	const ids = new Set<string>();
	if (typeof localStorage === 'undefined') return ids;
	for (let i = 0; i < localStorage.length; i++) {
		const k = localStorage.key(i);
		if (k?.startsWith('draft:')) ids.add(k.slice('draft:'.length));
	}
	return ids;
}

export function saveDraft(templateId: string, graph: unknown, baseVersion: number) {
	try {
		const draft: Draft = { graph, savedAt: Date.now(), baseVersion };
		localStorage.setItem(key(templateId), JSON.stringify(draft));
		draftIds.update((ids) => new Set(ids).add(templateId));
	} catch {
		/* quota plein : le brouillon est un confort, pas une garantie */
	}
}

export function loadDraft(templateId: string): Draft | null {
	try {
		const raw = localStorage.getItem(key(templateId));
		return raw ? (JSON.parse(raw) as Draft) : null;
	} catch {
		return null;
	}
}

export function clearDraft(templateId: string) {
	localStorage.removeItem(key(templateId));
	draftIds.update((ids) => {
		const next = new Set(ids);
		next.delete(templateId);
		return next;
	});
}

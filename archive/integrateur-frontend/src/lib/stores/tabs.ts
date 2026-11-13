/**
 * Onglets de templates ouverts dans le Studio (refonte UX phase 1).
 * Persistés par workspace : on retrouve sa session de travail.
 */

import { get, writable } from 'svelte/store';

export interface TemplateTab {
	id: string;
	name: string;
}

export const openTabs = writable<TemplateTab[]>([]);

let workspaceId: string | null = null;

function storageKey(ws: string): string {
	return `studio_tabs:${ws}`;
}

/** Charge les onglets du workspace courant (appelé par le layout Studio). */
export function loadTabs(ws: string) {
	workspaceId = ws;
	try {
		const raw = localStorage.getItem(storageKey(ws));
		openTabs.set(raw ? (JSON.parse(raw) as TemplateTab[]) : []);
	} catch {
		openTabs.set([]);
	}
}

function persist() {
	if (workspaceId) {
		localStorage.setItem(storageKey(workspaceId), JSON.stringify(get(openTabs)));
	}
}

/** Ouvre (ou met à jour le nom d') un onglet. */
export function openTab(tab: TemplateTab) {
	openTabs.update((tabs) => {
		const existing = tabs.find((t) => t.id === tab.id);
		if (existing) {
			existing.name = tab.name;
			return [...tabs];
		}
		return [...tabs, tab];
	});
	persist();
}

/** Ferme un onglet ; retourne l'onglet voisin à afficher (ou null). */
export function closeTab(id: string): TemplateTab | null {
	const tabs = get(openTabs);
	const index = tabs.findIndex((t) => t.id === id);
	const next = tabs[index + 1] ?? tabs[index - 1] ?? null;
	openTabs.set(tabs.filter((t) => t.id !== id));
	persist();
	return next;
}

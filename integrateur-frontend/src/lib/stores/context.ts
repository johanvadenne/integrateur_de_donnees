/**
 * Contexte de travail : organisation et workspace sélectionnés,
 * persistés en localStorage.
 */

import { get, writable } from 'svelte/store';

import { api } from '$lib/api/client';
import type { Organization, Workspace } from '$lib/api/types';

export const organizations = writable<Organization[]>([]);
export const workspaces = writable<Workspace[]>([]);
export const currentOrg = writable<Organization | null>(null);
export const currentWorkspace = writable<Workspace | null>(null);

currentOrg.subscribe((org) => {
	if (typeof localStorage === 'undefined') return;
	if (org) localStorage.setItem('current_org', org.id);
});
currentWorkspace.subscribe((ws) => {
	if (typeof localStorage === 'undefined') return;
	if (ws) localStorage.setItem('current_workspace', ws.id);
});

/**
 * Charge organisations + workspaces et restaure la sélection.
 * Retourne false si l'utilisateur n'a aucune organisation (→ onboarding).
 */
export async function loadContext(): Promise<boolean> {
	const orgs = await api.get<Organization[]>('/api/organizations');
	organizations.set(orgs);
	if (orgs.length === 0) return false;

	const savedOrg = localStorage.getItem('current_org');
	const org = orgs.find((o) => o.id === savedOrg) ?? orgs[0];
	currentOrg.set(org);

	const spaces = await api.get<Workspace[]>(`/api/organizations/${org.id}/workspaces`);
	workspaces.set(spaces);
	if (spaces.length === 0) return false;

	const savedWs = localStorage.getItem('current_workspace');
	currentWorkspace.set(spaces.find((w) => w.id === savedWs) ?? spaces[0]);
	return true;
}

/** Bascule d'organisation : recharge ses workspaces. */
export async function selectOrg(org: Organization) {
	currentOrg.set(org);
	const spaces = await api.get<Workspace[]>(`/api/organizations/${org.id}/workspaces`);
	workspaces.set(spaces);
	currentWorkspace.set(spaces[0] ?? null);
}

/**
 * Crée une organisation (avec un workspace « Principal » pour qu'elle soit
 * immédiatement utilisable) et bascule dessus.
 */
export async function createOrg(name: string): Promise<Organization> {
	const org = await api.post<Organization>('/api/organizations', { name });
	await api.post<Workspace>(`/api/organizations/${org.id}/workspaces`, { name: 'Principal' });
	organizations.update((list) => [...list, org]);
	await selectOrg(org);
	return org;
}

/** Crée un workspace dans l'organisation courante et bascule dessus. */
export async function createWorkspace(name: string): Promise<Workspace | null> {
	const org = get(currentOrg);
	if (!org) return null;
	const ws = await api.post<Workspace>(`/api/organizations/${org.id}/workspaces`, { name });
	workspaces.update((list) => [...list, ws]);
	currentWorkspace.set(ws);
	return ws;
}

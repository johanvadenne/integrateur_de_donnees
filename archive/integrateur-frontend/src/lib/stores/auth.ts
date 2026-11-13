/**
 * Session utilisateur (T-082) : access token JWT en mémoire (15 min),
 * refresh token en localStorage (7 j, rotation à chaque usage).
 */

import { writable, get } from 'svelte/store';

import type { TokenResponse, UserPublic } from '$lib/api/types';

const REFRESH_KEY = 'refresh_token';
import { getBaseUrl } from '$lib/stores/instance';

export const user = writable<UserPublic | null>(null);

let accessToken: string | null = null;

export function getAccessToken(): string | null {
	return accessToken;
}

function storeSession(tokens: TokenResponse) {
	accessToken = tokens.access_token;
	localStorage.setItem(REFRESH_KEY, tokens.refresh_token);
	user.set(tokens.user);
}

function clearSession() {
	accessToken = null;
	localStorage.removeItem(REFRESH_KEY);
	user.set(null);
}

/** Appel direct (sans passer par le client, pour éviter la récursion du 401). */
async function authCall(path: string, body: unknown): Promise<TokenResponse | null> {
	const response = await fetch(`${getBaseUrl()}${path}`, {
		method: 'POST',
		headers: { 'Content-Type': 'application/json' },
		body: JSON.stringify(body)
	});
	if (!response.ok) return null;
	return (await response.json()) as TokenResponse;
}

export async function login(email: string, password: string): Promise<string | null> {
	const response = await fetch(`${getBaseUrl()}/api/auth/login`, {
		method: 'POST',
		headers: { 'Content-Type': 'application/json' },
		body: JSON.stringify({ email, password })
	});
	if (!response.ok) {
		const payload = await response.json().catch(() => null);
		return payload?.message ?? `erreur ${response.status}`;
	}
	storeSession((await response.json()) as TokenResponse);
	return null;
}

export async function register(
	email: string,
	password: string,
	displayName: string
): Promise<string | null> {
	const response = await fetch(`${getBaseUrl()}/api/auth/register`, {
		method: 'POST',
		headers: { 'Content-Type': 'application/json' },
		body: JSON.stringify({ email, password, display_name: displayName || undefined })
	});
	if (!response.ok) {
		const payload = await response.json().catch(() => null);
		return payload?.message ?? `erreur ${response.status}`;
	}
	storeSession((await response.json()) as TokenResponse);
	return null;
}

/** Rafraîchit la session depuis le refresh token stocké. */
export async function tryRefresh(): Promise<boolean> {
	const refresh = localStorage.getItem(REFRESH_KEY);
	if (!refresh) return false;
	const tokens = await authCall('/api/auth/refresh', { refresh_token: refresh });
	if (!tokens) {
		clearSession();
		return false;
	}
	storeSession(tokens);
	return true;
}

/** Restaure la session au chargement de l'app (garde du layout). */
export async function restoreSession(): Promise<boolean> {
	if (accessToken && get(user)) return true;
	return tryRefresh();
}

export async function logout() {
	const refresh = localStorage.getItem(REFRESH_KEY);
	if (refresh) {
		await fetch(`${getBaseUrl()}/api/auth/logout`, {
			method: 'POST',
			headers: { 'Content-Type': 'application/json' },
			body: JSON.stringify({ refresh_token: refresh })
		}).catch(() => {});
	}
	clearSession();
}

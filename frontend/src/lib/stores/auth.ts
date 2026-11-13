/**
 * Session front (FT-01 / FT-08) : tokens hors localStorage durable.
 * sessionStorage conserve la session au rechargement (Ctrl+R / Ctrl+Shift+R)
 * et la purge à la fermeture de l’onglet.
 */

import { get, writable } from 'svelte/store';

import type { TokenResponse, UserPublic } from '#lib/api/types.js';
import { clearEnvironment, restoreEnvironment } from '#lib/stores/context.js';

const SESSION_KEY = 'borderflow.session';

export const user = writable<UserPublic | null>(null);

let accessToken: string | null = null;
let refreshToken: string | null = null;

type StoredSession = {
	access_token: string;
	refresh_token: string;
	user: UserPublic;
};

function persistSession() {
	if (typeof sessionStorage === 'undefined') return;
	if (!accessToken || !refreshToken) {
		sessionStorage.removeItem(SESSION_KEY);
		return;
	}
	const current = get(user);
	if (!current) {
		sessionStorage.removeItem(SESSION_KEY);
		return;
	}
	const payload: StoredSession = {
		access_token: accessToken,
		refresh_token: refreshToken,
		user: current
	};
	sessionStorage.setItem(SESSION_KEY, JSON.stringify(payload));
}

function restoreSession() {
	if (typeof sessionStorage === 'undefined') return;
	const raw = sessionStorage.getItem(SESSION_KEY);
	if (!raw) return;
	try {
		const parsed = JSON.parse(raw) as StoredSession;
		if (!parsed?.access_token || !parsed?.refresh_token || !parsed?.user) {
			sessionStorage.removeItem(SESSION_KEY);
			return;
		}
		accessToken = parsed.access_token;
		refreshToken = parsed.refresh_token;
		user.set(parsed.user);
		restoreEnvironment();
	} catch {
		sessionStorage.removeItem(SESSION_KEY);
	}
}

restoreSession();

export function getAccessToken(): string | null {
	return accessToken;
}

function storeSession(tokens: TokenResponse) {
	accessToken = tokens.access_token;
	refreshToken = tokens.refresh_token;
	user.set(tokens.user);
	persistSession();
}

export function clearSession() {
	accessToken = null;
	refreshToken = null;
	user.set(null);
	clearEnvironment();
	if (typeof sessionStorage !== 'undefined') {
		sessionStorage.removeItem(SESSION_KEY);
	}
}

async function readError(response: Response, fallback: string): Promise<string> {
	const payload = (await response.json().catch(() => null)) as { message?: string } | null;
	return payload?.message ?? fallback;
}

export async function login(email: string, password: string): Promise<string | null> {
	const response = await fetch('/api/auth/login', {
		method: 'POST',
		headers: { 'Content-Type': 'application/json' },
		body: JSON.stringify({ email, password })
	});

	if (!response.ok) {
		return readError(response, 'Email ou mot de passe incorrect.');
	}

	storeSession((await response.json()) as TokenResponse);
	return null;
}

export async function register(
	email: string,
	password: string,
	displayName: string
): Promise<string | null> {
	const response = await fetch('/api/auth/register', {
		method: 'POST',
		headers: { 'Content-Type': 'application/json' },
		body: JSON.stringify({
			email,
			password,
			display_name: displayName.trim() || undefined
		})
	});

	if (!response.ok) {
		return readError(response, 'Impossible de créer le compte.');
	}

	storeSession((await response.json()) as TokenResponse);
	return null;
}

export function logout() {
	stopActivityKeepalive();
	const token = refreshToken;
	clearSession();
	if (token) {
		void fetch('/api/auth/logout', {
			method: 'POST',
			headers: { 'Content-Type': 'application/json' },
			body: JSON.stringify({ refresh_token: token })
		});
	}
}

export async function refreshSession(): Promise<boolean> {
	const token = refreshToken;
	if (!token) return false;
	try {
		const response = await fetch('/api/auth/refresh', {
			method: 'POST',
			headers: { 'Content-Type': 'application/json' },
			body: JSON.stringify({ refresh_token: token })
		});
		if (!response.ok) return false;
		storeSession((await response.json()) as TokenResponse);
		return true;
	} catch {
		return false;
	}
}

let activityTimer: ReturnType<typeof setInterval> | null = null;
let lastActivityAt = 0;
let activityBound = false;

function markActivity() {
	lastActivityAt = Date.now();
}

/** Renouvelle le token tant que l’utilisateur est actif dans l’app. */
export function startActivityKeepalive(idleMs = 4 * 60_000, tickMs = 60_000) {
	if (typeof window === 'undefined') return;
	if (!activityBound) {
		activityBound = true;
		for (const ev of ['pointerdown', 'keydown', 'mousemove', 'focus'] as const) {
			window.addEventListener(ev, markActivity, { passive: true });
		}
		document.addEventListener('visibilitychange', () => {
			if (document.visibilityState === 'visible') markActivity();
		});
	}
	markActivity();
	if (activityTimer) return;
	activityTimer = setInterval(() => {
		if (!refreshToken) return;
		if (Date.now() - lastActivityAt > idleMs) return;
		void refreshSession();
	}, tickMs);
}

export function stopActivityKeepalive() {
	if (activityTimer) {
		clearInterval(activityTimer);
		activityTimer = null;
	}
}

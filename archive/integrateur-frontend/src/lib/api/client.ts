/**
 * Client HTTP vers integrateur-api (T-004/T-082).
 *
 * - Base URL : vide en prod (même Nginx), VITE_API_BASE_URL en dev/desktop.
 * - Authorization: Bearer <access_token> injecté automatiquement.
 * - Sur 401 : tentative de refresh (rotation du refresh token) puis rejeu
 *   unique de la requête ; sinon déconnexion.
 */

import { getAccessToken, tryRefresh } from '$lib/stores/auth';

import { getBaseUrl } from '$lib/stores/instance';

export class ApiError extends Error {
	constructor(
		public status: number,
		public code: string,
		message: string
	) {
		super(message);
	}
}

async function rawRequest<T>(method: string, path: string, body?: unknown): Promise<T> {
	const headers: Record<string, string> = { 'Content-Type': 'application/json' };
	const token = getAccessToken();
	if (token) headers['Authorization'] = `Bearer ${token}`;

	const response = await fetch(`${getBaseUrl()}${path}`, {
		method,
		headers,
		body: body === undefined ? undefined : JSON.stringify(body)
	});

	if (!response.ok) {
		const payload = await response.json().catch(() => null);
		throw new ApiError(
			response.status,
			payload?.error ?? 'unknown',
			payload?.message ?? response.statusText
		);
	}
	// Corps vide (204, ou 201 « Created » sans payload) : rien à parser.
	if (response.status === 204) return undefined as T;
	const text = await response.text();
	return (text ? JSON.parse(text) : undefined) as T;
}

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
	try {
		return await rawRequest<T>(method, path, body);
	} catch (e) {
		// Access token expiré (15 min) : refresh puis rejeu unique
		if (e instanceof ApiError && e.status === 401 && !path.startsWith('/api/auth/')) {
			const refreshed = await tryRefresh();
			if (refreshed) return rawRequest<T>(method, path, body);
		}
		throw e;
	}
}

export const api = {
	get: <T>(path: string) => request<T>('GET', path),
	post: <T>(path: string, body?: unknown) => request<T>('POST', path, body),
	put: <T>(path: string, body?: unknown) => request<T>('PUT', path, body),
	delete: <T>(path: string) => request<T>('DELETE', path)
};

export interface HealthResponse {
	status: string;
	version: string;
	database: { connected: boolean };
	engine: { healthy: boolean; version?: string; error?: string };
}

export const apiHealth = () => api.get<HealthResponse>('/api/health');

import { goto } from '$app/navigation';

import { clearSession, getAccessToken } from '#lib/stores/auth.js';

export class ApiError extends Error {
	status: number;

	constructor(status: number, message: string) {
		super(message);
		this.status = status;
	}
}

let redirectingAuth = false;

function handleUnauthorized() {
	if (redirectingAuth) return;
	if (typeof window === 'undefined') return;
	if (window.location.pathname.startsWith('/login')) return;
	redirectingAuth = true;
	clearSession();
	void goto('/login').finally(() => {
		redirectingAuth = false;
	});
}

export async function apiFetch<T>(path: string, init: RequestInit = {}): Promise<T> {
	const headers = new Headers(init.headers);
	if (!headers.has('Content-Type') && init.body) {
		headers.set('Content-Type', 'application/json');
	}
	const token = getAccessToken();
	if (token) headers.set('Authorization', `Bearer ${token}`);

	const response = await fetch(path, { ...init, headers });
	if (!response.ok) {
		if (response.status === 401) {
			handleUnauthorized();
		}
		const payload = (await response.json().catch(() => null)) as { message?: string } | null;
		throw new ApiError(
			response.status,
			payload?.message ??
				(response.status === 401 ? 'Session expirée, reconnectez-vous.' : `erreur ${response.status}`)
		);
	}
	if (response.status === 204) return undefined as T;
	return (await response.json()) as T;
}

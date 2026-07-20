/**
 * Instance serveur (T-146) : en desktop (Tauri), l'application est un client
 * d'une instance distante — l'URL est configurable et persistée. En web,
 * l'API est servie derrière le même Nginx (base vide) ou via VITE_API_BASE_URL.
 */

const STORAGE_KEY = 'api_base_url';

export function isDesktop(): boolean {
	return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export function getBaseUrl(): string {
	if (typeof localStorage !== 'undefined') {
		const stored = localStorage.getItem(STORAGE_KEY);
		if (stored) return stored;
	}
	return import.meta.env.VITE_API_BASE_URL ?? '';
}

export function setBaseUrl(url: string) {
	const trimmed = url.trim().replace(/\/+$/, '');
	if (trimmed) localStorage.setItem(STORAGE_KEY, trimmed);
	else localStorage.removeItem(STORAGE_KEY);
}

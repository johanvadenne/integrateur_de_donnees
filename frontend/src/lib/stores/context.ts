import { writable } from 'svelte/store';

import type { Environment } from '#lib/api/types.js';

const ENV_KEY = 'borderflow.environment';

export const environment = writable<Environment | null>(null);

export function selectEnvironment(env: Environment) {
	environment.set(env);
	if (typeof sessionStorage !== 'undefined') {
		sessionStorage.setItem(ENV_KEY, JSON.stringify(env));
	}
}

export function restoreEnvironment() {
	if (typeof sessionStorage === 'undefined') return;
	const raw = sessionStorage.getItem(ENV_KEY);
	if (!raw) return;
	try {
		const parsed = JSON.parse(raw) as Environment;
		if (parsed?.id) environment.set(parsed);
	} catch {
		sessionStorage.removeItem(ENV_KEY);
	}
}

export function clearEnvironment() {
	environment.set(null);
	if (typeof sessionStorage !== 'undefined') {
		sessionStorage.removeItem(ENV_KEY);
	}
}

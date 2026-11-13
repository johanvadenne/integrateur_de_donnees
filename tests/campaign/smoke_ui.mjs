#!/usr/bin/env node
/**
 * Smoke UI minimal FT-15 — vérifie que le front répond et les routes Ops/studio existent.
 * Ne remplace pas un parcours Playwright complet.
 */
const FRONT = process.env.FRONT || 'http://127.0.0.1:5173';

async function check(path) {
	const res = await fetch(`${FRONT}${path}`, { redirect: 'manual' });
	if (res.status >= 500) throw new Error(`${path} → ${res.status}`);
	return res.status;
}

const statuses = await Promise.all([
	check('/'),
	check('/ops'),
	check('/ops/executions'),
	check('/login')
]);
console.log('smoke_ui statuses', statuses.join(','));
console.log('PASS smoke_ui routes front joignables');

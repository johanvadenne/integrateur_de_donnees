import { ApiError, apiFetch } from '#lib/api/client.js';

/** Ouvre l’explorateur système via l’API. `null` = annulé. */
export async function pickHostDir(environmentId: string): Promise<string | null> {
	try {
		const result = await apiFetch<{ path: string }>(
			`/api/environments/${environmentId}/fs/pick-dir`,
			{ method: 'POST' }
		);
		return result.path;
	} catch (e) {
		if (e instanceof ApiError && (e.status === 409 || /annul/i.test(e.message))) {
			return null;
		}
		throw e;
	}
}

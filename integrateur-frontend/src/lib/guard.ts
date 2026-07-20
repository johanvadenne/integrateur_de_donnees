/** Garde de session partagée par les layouts des trois espaces. */

import { goto } from '$app/navigation';

import { restoreSession } from '$lib/stores/auth';
import { loadContext } from '$lib/stores/context';

/** Retourne true si la session et le contexte sont prêts, sinon redirige. */
export async function ensureReady(): Promise<boolean> {
	if (!(await restoreSession())) {
		goto('/login');
		return false;
	}
	if (!(await loadContext())) {
		goto('/onboarding');
		return false;
	}
	return true;
}

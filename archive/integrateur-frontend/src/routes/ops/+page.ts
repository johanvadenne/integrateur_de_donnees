import { redirect } from '@sveltejs/kit';

// Retour test 05 : la vue d'ensemble est supprimée — l'espace Supervision
// s'ouvre directement sur les exécutions.
export const load = () => {
	redirect(307, '/ops/executions');
};

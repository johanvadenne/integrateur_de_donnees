/** Règles de refus d’arête canvas (extraites du studio — FT-24 P4 / FT-06). */

import { isReadOnlyNode, isWriteOnlyNode } from './catalog';

export type WireNode = {
	id: string;
	nodeType: string;
	outputs: Record<string, unknown>;
	inputs: Record<string, unknown>;
	config?: Record<string, unknown>;
};

export type WireLink = {
	source: string;
	target: string;
	sourceOutput?: string;
	targetInput?: string;
};

export type WireConnection = {
	source: string;
	target: string;
	sourceOutput?: string;
	targetInput?: string;
};

/** Message de refus, ou `null` si la liaison est acceptée. */
export function rejectWireMessage(
	source: WireNode | undefined,
	target: WireNode | undefined,
	link: WireLink,
	existing: WireConnection[]
): string | null {
	if (!source || !target) return 'Liaison invalide';
	if (isWriteOnlyNode(source.nodeType, source.config)) {
		return source.nodeType === 'target'
			? 'Une cible n’émet pas'
			: 'Pas de liaison après une écriture';
	}
	if (isReadOnlyNode(target.nodeType, target.config)) {
		return target.nodeType === 'source'
			? 'Une source ne reçoit pas'
			: 'Pas de liaison avant une lecture';
	}
	if (source.id === target.id) return 'Boucle refusée';
	const outPort = String(link.sourceOutput ?? '');
	const inPort = String(link.targetInput ?? '');
	if (outPort && !source.outputs[outPort]) return 'Port de sortie inconnu';
	if (inPort && !target.inputs[inPort]) return 'Port d’entrée inconnu';
	const multiOut =
		source.nodeType === 'switch' ||
		source.nodeType === 'if_else' ||
		/^sheet_\d+$/.test(outPort);
	if (multiOut && outPort) {
		const busy = existing.some((c) => c.source === source.id && c.sourceOutput === outPort);
		if (busy) return `Port « ${outPort} » déjà relié`;
	}
	if (inPort) {
		const busyIn = existing.some((c) => c.target === target.id && c.targetInput === inPort);
		if (busyIn) return `Port « ${inPort} » déjà relié`;
	}
	return null;
}

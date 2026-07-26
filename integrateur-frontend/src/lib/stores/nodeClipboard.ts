/**
 * Presse-papiers de nœuds (retour test 04) : copier/coller un nœud dans le
 * même template ou dans un autre. Le store en mémoire survit à la navigation
 * interne (SPA) ; le presse-papiers système sert de relais entre onglets de
 * navigateur distincts.
 */

export interface CopiedNode {
	type: string;
	config: Record<string, unknown>;
	error_handling?: unknown;
}

const MARKER = 'borderflow/nodes@1';

let nodes: CopiedNode[] = [];

export function setCopiedNodes(next: CopiedNode[]): void {
	nodes = next.map((n) => structuredClone(n));
}

export function getCopiedNodes(): CopiedNode[] {
	return nodes.map((n) => structuredClone(n));
}

/** Sérialise pour le presse-papiers système (relais inter-onglets). */
export function serializeForClipboard(next: CopiedNode[]): string {
	return JSON.stringify({ kind: MARKER, nodes: next });
}

/** Parse une charge presse-papiers ; renvoie null si ce n'est pas la nôtre. */
export function parseClipboard(text: string): CopiedNode[] | null {
	try {
		const parsed = JSON.parse(text);
		if (parsed && parsed.kind === MARKER && Array.isArray(parsed.nodes)) {
			return parsed.nodes as CopiedNode[];
		}
	} catch {
		/* pas du JSON, ou pas notre format */
	}
	return null;
}

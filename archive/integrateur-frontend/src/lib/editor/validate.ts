/**
 * Validation du pipeline dans l'éditeur (audit UX).
 *
 * Constat : un nœud auquel il manque un champ requis ne se signalait qu'à
 * l'exécution — le moteur échouait au bout de quelques secondes avec un message
 * du genre « transform/filter : config.condition requise ». Ces règles
 * reproduisent, côté éditeur, les exigences du moteur (voir `nodes.rs`,
 * `transform.rs`, `connectors.rs`) pour prévenir avant de lancer.
 *
 * Volontairement conservatrices : on ne signale que ce dont le moteur est
 * certain d'avoir besoin. Tout le reste passe — mieux vaut manquer un problème
 * que crier au loup sur un pipeline valide.
 */

import { nodeDefOrFallback, TABULAR_CONNECTORS } from './catalog';
import type { TemplateGraph, TemplateNode } from './rete';

export interface Issue {
	nodeId: string;
	/** `error` = le moteur échouera ; `warning` = probablement une erreur de câblage. */
	severity: 'error' | 'warning';
	message: string;
}

type Config = Record<string, unknown>;

function isBlank(value: unknown): boolean {
	if (value === undefined || value === null) return true;
	if (typeof value === 'string') return value.trim() === '';
	if (Array.isArray(value)) return value.length === 0;
	return false;
}

/** Champs exigés par le moteur, par type de nœud. */
const REQUIRED: Record<string, string[]> = {
	'input/inline': ['rows'],
	'pipeline/call': ['template_id'],
	'control/if_else': ['condition'],
	'control/switch': ['cases'],
	'control/wait': ['duration_ms'],
	'control/foreach': ['path'],
	'transform/filter': ['condition'],
	'transform/map': ['operations'],
	'transform/join': ['left_key'],
	'transform/aggregate': ['aggregations'],
	'transform/sort': ['by'],
	'transform/deduplicate': ['keys'],
	'script/javascript': ['code'],
	'script/python': ['code'],
	'connector/file_read': ['path'],
	'connector/file_write': ['path'],
	'connector/http_request': ['url']
};

/** Libellé lisible d'un champ de configuration. */
const FIELD_LABELS: Record<string, string> = {
	rows: 'les lignes',
	template_id: 'le pipeline appelé',
	condition: 'la condition',
	cases: 'les cas',
	duration_ms: 'la durée',
	path: 'le chemin',
	operations: 'les opérations',
	left_key: 'la clé de jointure',
	aggregations: 'les agrégations',
	by: 'le critère de tri',
	keys: 'les clés',
	code: 'le code',
	url: "l'URL",
	connection_id: 'la connexion',
	table: 'la table',
	conflict_key: 'la clé de conflit'
};

function missing(field: string): string {
	return `Renseignez ${FIELD_LABELS[field] ?? `« ${field} »`}.`;
}

/** Contrôles propres aux connecteurs tabulaires (base de données, tableurs…). */
function connectorIssues(node: TemplateNode, config: Config): Issue[] {
	const issues: Issue[] = [];
	if (isBlank(config.connection_id)) {
		issues.push({ nodeId: node.id, severity: 'error', message: missing('connection_id') });
		return issues; // sans connexion, le reste n'a pas de sens
	}
	const operation = (config.operation as string) ?? 'read';
	const target = config.table ?? config.collection ?? config.table_id;
	if (operation === 'read') {
		if (isBlank(target) && isBlank(config.query) && isBlank(config.statement)) {
			issues.push({
				nodeId: node.id,
				severity: 'error',
				message: 'Choisissez une table, une vue ou une requête à lire.'
			});
		}
	} else {
		if (isBlank(target) && isBlank(config.procedure) && isBlank(config.statement)) {
			issues.push({
				nodeId: node.id,
				severity: 'error',
				message: 'Choisissez une destination : table, procédure ou requête.'
			});
		}
		if (config.mode === 'upsert' && isBlank(config.conflict_key)) {
			issues.push({ nodeId: node.id, severity: 'error', message: missing('conflict_key') });
		}
	}
	return issues;
}

/**
 * Analyse le graphe et rend la liste des problèmes, dans l'ordre des nœuds.
 */
export function validateGraph(graph: TemplateGraph): Issue[] {
	const nodes = graph.nodes ?? [];
	const edges = graph.edges ?? [];
	const issues: Issue[] = [];

	for (const node of nodes) {
		const config = (node.config ?? {}) as Config;
		const def = nodeDefOrFallback(node.type);

		for (const field of REQUIRED[node.type] ?? []) {
			if (isBlank(config[field])) {
				issues.push({ nodeId: node.id, severity: 'error', message: missing(field) });
			}
		}
		if (TABULAR_CONNECTORS.has(node.type)) {
			issues.push(...connectorIssues(node, config));
		}

		// Câblage : un nœud qui attend une entrée mais n'en reçoit aucune ne verra
		// jamais de données (les sources n'ont pas de port d'entrée).
		const hasInputPort = def.inputs.length > 0;
		const fed = edges.some((edge) => edge.target === node.id);
		const consumed = edges.some((edge) => edge.source === node.id);
		const isRead = TABULAR_CONNECTORS.has(node.type) && (config.operation ?? 'read') === 'read';
		if (hasInputPort && !fed && !isRead && node.type !== 'input/upstream') {
			issues.push({
				nodeId: node.id,
				severity: 'warning',
				message: 'Rien n’est branché en entrée : ce nœud ne recevra aucune donnée.'
			});
		}
		const isSink =
			node.type === 'connector/file_write' ||
			(TABULAR_CONNECTORS.has(node.type) && config.operation === 'write');
		if (def.outputs.length > 0 && !consumed && !isSink && nodes.length > 1) {
			issues.push({
				nodeId: node.id,
				severity: 'warning',
				message: 'La sortie de ce nœud n’est utilisée nulle part.'
			});
		}
	}

	return issues;
}

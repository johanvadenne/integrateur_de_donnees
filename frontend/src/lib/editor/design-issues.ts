import { isReadOnlyNode, isWriteOnlyNode, moduleDef, type ModuleKind } from './catalog';
import type { FlowEditor } from './rete';

export type DesignSeverity = 'error' | 'warning';

export type DesignIssue = {
	id: string;
	nodeId: string | null;
	severity: DesignSeverity;
	message: string;
};

/** Règles de conception v0 — extensibles au fur et à mesure. */
export function collectDesignIssues(
	editor: FlowEditor | null,
	knownConnectionIds?: Set<string> | null
): DesignIssue[] {
	if (!editor) return [];
	const issues: DesignIssue[] = [];
	const nodes = editor.serialize().nodes.map((n) => ({
		id: n.id,
		type: n.type as ModuleKind,
		config: n.config ?? {},
		label: String(n.config?.label ?? moduleDef(n.type).label)
	}));
	const edges = editor.getConnections();

	if (nodes.length === 0) {
		issues.push({
			id: 'graph-empty',
			nodeId: null,
			severity: 'warning',
			message: 'Le flux ne contient aucun module.'
		});
		return issues;
	}

	const incoming = new Map<string, typeof edges>();
	const outgoing = new Map<string, typeof edges>();
	for (const edge of edges) {
		const ins = incoming.get(edge.target) ?? [];
		ins.push(edge);
		incoming.set(edge.target, ins);
		const outs = outgoing.get(edge.source) ?? [];
		outs.push(edge);
		outgoing.set(edge.source, outs);
	}

	const hasSource = nodes.some((n) => isReadOnlyNode(n.type, n.config));
	const hasTarget = nodes.some((n) => isWriteOnlyNode(n.type, n.config));
	if (hasTarget && !hasSource) {
		issues.push({
			id: 'missing-source',
			nodeId: null,
			severity: 'warning',
			message: 'Aucune lecture : une écriture seule ne peut pas recevoir de données.'
		});
	}

	for (const node of nodes) {
		const conf = node.config;
		const ins = incoming.get(node.id) ?? [];
		const outs = outgoing.get(node.id) ?? [];
		const readOnly = isReadOnlyNode(node.type, conf);
		const writeOnly = isWriteOnlyNode(node.type, conf);

		if (readOnly || writeOnly) {
			const connId = String(conf.connection_id ?? '').trim();
			if (!connId) {
				issues.push({
					id: `${node.id}-conn`,
					nodeId: node.id,
					severity: 'error',
					message: `${node.label} : connecteur manquant.`
				});
			} else if (
				knownConnectionIds &&
				knownConnectionIds.size > 0 &&
				!knownConnectionIds.has(connId)
			) {
				issues.push({
					id: `${node.id}-conn-missing`,
					nodeId: node.id,
					severity: 'error',
					message: `${node.label} : connecteur introuvable.`
				});
			}
			if (!String(conf.path ?? '').trim()) {
				issues.push({
					id: `${node.id}-path`,
					nodeId: node.id,
					severity: 'error',
					message: `${node.label} : chemin fichier manquant.`
				});
			}
		}

		if (readOnly) {
			if (outs.length === 0) {
				issues.push({
					id: `${node.id}-orphan-out`,
					nodeId: node.id,
					severity: 'warning',
					message: `${node.label} : aucune sortie reliée.`
				});
			}
		}

		if (writeOnly) {
			if (ins.length === 0) {
				issues.push({
					id: `${node.id}-orphan-in`,
					nodeId: node.id,
					severity: 'error',
					message: `${node.label} : aucune entrée reliée.`
				});
			} else if (!Array.isArray(conf.mappings) || conf.mappings.length === 0) {
				issues.push({
					id: `${node.id}-map`,
					nodeId: node.id,
					severity: 'warning',
					message: `${node.label} : aucune assignation de champs.`
				});
			}
		}

		if (node.type === 'join') {
			const hasLeft = ins.some((e) => e.targetInput === 'left');
			const hasRight = ins.some((e) => e.targetInput === 'right');
			if (!hasLeft || !hasRight) {
				issues.push({
					id: `${node.id}-join-ins`,
					nodeId: node.id,
					severity: 'error',
					message: `${node.label} : reliez les entrées gauche et droite.`
				});
			}
			if (!String(conf.left_key ?? '').trim() || !String(conf.right_key ?? '').trim()) {
				issues.push({
					id: `${node.id}-join-keys`,
					nodeId: node.id,
					severity: 'error',
					message: `${node.label} : clés de jointure manquantes.`
				});
			}
			if (outs.length === 0) {
				issues.push({
					id: `${node.id}-join-out`,
					nodeId: node.id,
					severity: 'warning',
					message: `${node.label} : aucune sortie reliée.`
				});
			}
			continue;
		}

		const processOnes = new Set([
			'filter',
			'transform',
			'script',
			'switch',
			'aggregate',
			'sort',
			'deduplicate',
			'if_else'
		]);
		if (!processOnes.has(node.type)) continue;

		if (ins.length === 0) {
			issues.push({
				id: `${node.id}-in`,
				nodeId: node.id,
				severity: 'error',
				message: `${node.label} : aucune entrée reliée.`
			});
		}
		if (outs.length === 0) {
			issues.push({
				id: `${node.id}-out`,
				nodeId: node.id,
				severity: 'warning',
				message: `${node.label} : aucune sortie reliée.`
			});
		}

		if (
			(node.type === 'filter' || node.type === 'if_else') &&
			!String(conf.expression ?? '').trim()
		) {
			issues.push({
				id: `${node.id}-expr`,
				nodeId: node.id,
				severity: 'error',
				message: `${node.label} : expression vide.`
			});
		}

		if (node.type === 'switch') {
			if (!String(conf.field ?? '').trim()) {
				issues.push({
					id: `${node.id}-field`,
					nodeId: node.id,
					severity: 'error',
					message: `${node.label} : champ manquant.`
				});
			}
			const cases = Array.isArray(conf.cases) ? conf.cases : [];
			if (cases.length === 0) {
				issues.push({
					id: `${node.id}-cases`,
					nodeId: node.id,
					severity: 'warning',
					message: `${node.label} : aucun case.`
				});
			}
			const byPort = new Map<string, number>();
			for (const e of outs) {
				const p = e.sourceOutput ?? 'default';
				byPort.set(p, (byPort.get(p) ?? 0) + 1);
			}
			for (const [port, n] of byPort) {
				if (n > 1) {
					issues.push({
						id: `${node.id}-port-${port}`,
						nodeId: node.id,
						severity: 'error',
						message: `${node.label} : plusieurs liaisons sur « ${port} ».`
					});
				}
			}
		}

		if (node.type === 'if_else') {
			const byPort = new Map<string, number>();
			for (const e of outs) {
				const p = e.sourceOutput ?? 'true';
				byPort.set(p, (byPort.get(p) ?? 0) + 1);
			}
			for (const [port, n] of byPort) {
				if (n > 1) {
					issues.push({
						id: `${node.id}-port-${port}`,
						nodeId: node.id,
						severity: 'error',
						message: `${node.label} : plusieurs liaisons sur « ${port} ».`
					});
				}
			}
		}

		if (node.type === 'transform') {
			const vars = Array.isArray(conf.variables)
				? conf.variables
				: Array.isArray(conf.rules)
					? conf.rules
					: [];
			if (vars.length === 0) {
				issues.push({
					id: `${node.id}-vars`,
					nodeId: node.id,
					severity: 'warning',
					message: `${node.label} : aucune variable.`
				});
			}
		}

		if (node.type === 'script') {
			const src = String(conf.source ?? '')
				.replace(/^\/\/.*$/gm, '')
				.trim();
			if (!src) {
				issues.push({
					id: `${node.id}-script`,
					nodeId: node.id,
					severity: 'error',
					message: `${node.label} : code vide.`
				});
			}
		}

		const incomingMode = String(conf.incoming_mode ?? 'all');
		const incomingFields = Array.isArray(conf.incoming_fields) ? conf.incoming_fields : [];
		if (incomingMode === 'include' && incomingFields.length === 0) {
			issues.push({
				id: `${node.id}-incoming-empty`,
				nodeId: node.id,
				severity: 'warning',
				message: `${node.label} : include sans champs.`
			});
		}

		if (node.type === 'sort') {
			const keys = Array.isArray(conf.keys) ? conf.keys : [];
			if (keys.length === 0) {
				issues.push({
					id: `${node.id}-sort`,
					nodeId: node.id,
					severity: 'error',
					message: `${node.label} : aucune clé de tri.`
				});
			}
		}

		if (node.type === 'deduplicate') {
			const keys = Array.isArray(conf.keys) ? conf.keys : [];
			if (keys.length === 0) {
				issues.push({
					id: `${node.id}-dedupe`,
					nodeId: node.id,
					severity: 'warning',
					message: `${node.label} : aucune clé (toutes colonnes).`
				});
			}
		}

		if (node.type === 'aggregate') {
			const metrics = Array.isArray(conf.metrics) ? conf.metrics : [];
			if (metrics.length === 0) {
				issues.push({
					id: `${node.id}-metrics`,
					nodeId: node.id,
					severity: 'error',
					message: `${node.label} : aucune métrique.`
				});
			}
		}
	}

	return issues;
}

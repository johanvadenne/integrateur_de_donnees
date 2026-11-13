/**
 * Intégration Rete.js v2 (T-087/T-091) : canvas node-based, sérialisation
 * bidirectionnelle avec le format de template du moteur.
 */

import { ClassicPreset, NodeEditor, type GetSchemes } from 'rete';
import { AreaExtensions, AreaPlugin } from 'rete-area-plugin';
import { ConnectionPlugin, Presets as ConnectionPresets } from 'rete-connection-plugin';
// Variante Svelte 5 du plugin (le point d'entrée racine cible Svelte 3/4)
import { Presets as SveltePresets, SveltePlugin, type SvelteArea2D } from 'rete-svelte-plugin/5';

import { CATEGORIES, nodeDefOrFallback, TABULAR_CONNECTORS } from './catalog';
import CanvasNode from './CanvasNode.svelte';
import CanvasSocket from './CanvasSocket.svelte';

/** Nœud du template (format spec §15.1, identique au moteur). */
export interface TemplateNode {
	id: string;
	type: string;
	position?: { x: number; y: number };
	config?: Record<string, unknown>;
	error_handling?: Record<string, unknown>;
}

export interface TemplateEdge {
	source: string;
	target: string;
	source_port?: string;
	target_port?: string;
}

export interface TemplateGraph {
	nodes: TemplateNode[];
	edges: TemplateEdge[];
	[key: string]: unknown; // variables, metadata, triggers… préservés tels quels
}

/** État d'exécution affiché en badge sur le nœud (T-093). */
export interface RunState {
	status: 'running' | 'success' | 'failed' | 'paused';
	rows?: number;
	ms?: number;
	error?: string;
}

const socket = new ClassicPreset.Socket('data');

/**
 * Sens d'un nœud connecteur (retour test 06) : une LECTURE est une source (rien
 * en amont), une ÉCRITURE est un puits (rien en aval). Même règle que le moteur
 * (`is_write_connector`) : `file_write` écrit toujours, les connecteurs
 * tabulaires suivent `config.operation` (défaut = read, comme le moteur).
 * `null` = aucune contrainte (nœud non concerné, ex. HTTP bidirectionnel).
 */
export function connectorDirection(node: PipelineNode): 'read' | 'write' | null {
	if (node.nodeType === 'connector/file_write') return 'write';
	if (node.nodeType === 'connector/file_read') return 'read';
	if (!TABULAR_CONNECTORS.has(node.nodeType)) return null;
	return node.config?.operation === 'write' ? 'write' : 'read';
}

/** Ports effectifs selon le sens lecture/écriture (masque entrée ou sortie). */
export function effectivePorts(node: PipelineNode): { inputs: string[]; outputs: string[] } {
	const def = nodeDefOrFallback(node.nodeType);
	const direction = connectorDirection(node);
	if (direction === 'read') {
		return { inputs: [], outputs: def.outputs.length > 0 ? [...def.outputs] : ['output'] };
	}
	if (direction === 'write') {
		return { inputs: def.inputs.length > 0 ? [...def.inputs] : ['input'], outputs: [] };
	}
	return { inputs: [...def.inputs], outputs: [...def.outputs] };
}

export class PipelineNode extends ClassicPreset.Node {
	width = 200;
	height = 100;
	nodeType: string;
	config: Record<string, unknown>;
	errorHandling: Record<string, unknown> | undefined;
	accent: string;
	runState: RunState | undefined;
	breakpoint = false;
	/** Problème de configuration détecté (validation éditeur, audit UX). */
	issue: 'error' | 'warning' | undefined;

	constructor(type: string, config: Record<string, unknown> = {}, id?: string) {
		const def = nodeDefOrFallback(type);
		super(def.label);
		if (id) this.id = id;
		this.nodeType = type;
		this.config = config;
		this.accent = CATEGORIES[def.category]?.color ?? '#64748b';
		// Ports initiaux selon le sens (lecture = sortie seule, écriture = entrée seule).
		const ports = effectivePorts(this);
		for (const name of ports.inputs) {
			this.addInput(name, new ClassicPreset.Input(socket, name));
		}
		for (const name of ports.outputs) {
			this.addOutput(name, new ClassicPreset.Output(socket, name));
		}
		this.height = 76 + Math.max(ports.inputs.length, ports.outputs.length, 1) * 24;
	}
}

// Schémas typés sur les classes de base ClassicPreset (contrainte de variance
// des plugins Rete) ; nos nœuds sont toujours des PipelineNode au runtime.
type BaseNode = ClassicPreset.Node;
type Connection = ClassicPreset.Connection<BaseNode, BaseNode>;
type Schemes = GetSchemes<BaseNode, Connection>;
type AreaExtra = SvelteArea2D<Schemes>;

export interface PipelineEditor {
	/** Remplace le graphe courant par celui du template. */
	load(graph: TemplateGraph, options?: { fit?: boolean }): Promise<void>;
	/** Sérialise le canvas vers les champs nodes/edges du template. */
	serialize(): { nodes: TemplateNode[]; edges: TemplateEdge[] };
	/** Ajoute un nœud — au point de dépôt (coordonnées client) ou au centre. */
	addNode(type: string, at?: { x: number; y: number }): Promise<string>;
	/** Supprime un nœud et ses connexions. */
	removeNode(id: string): Promise<void>;
	/** Change le type d'un nœud en place (nœud Connexion : choix du service). */
	changeNodeType(id: string, type: string): Promise<void>;
	/** Ids des nœuds sélectionnés (Ctrl+clic = sélection multiple). */
	getSelectedIds(): string[];
	/** Récupère un nœud (pour le panel de propriétés). */
	getNode(id: string): PipelineNode | undefined;
	/** Sélectionne un nœud sur le canvas (clic sur une ligne de console). */
	selectNode(id: string): void;
	/** Redessine un nœud (après édition de sa config). */
	refreshNode(id: string): void;
	/** Badge d'état d'exécution sur le nœud (T-093). */
	setNodeStatus(id: string, status: RunState['status'] | null, info?: Partial<RunState>): void;
	clearStatuses(): void;
	/** Marque/démarque un point d'arrêt (debug pas-à-pas). */
	setBreakpoint(id: string, on: boolean): void;
	/** Pastille « configuration incomplète » sur les nœuds concernés. */
	setIssues(levels: Record<string, 'error' | 'warning'>): void;
	/** Recadre la vue sur l'ensemble des nœuds. */
	fitView(): Promise<void>;
	destroy(): void;
}

export async function createPipelineEditor(
	container: HTMLElement,
	onSelect: (nodeId: string | null) => void,
	onChange: () => void,
	/** Connexion refusée par les garde-fous de câblage (retour test 06). */
	onReject?: (reason: 'read_input' | 'write_output') => void
): Promise<PipelineEditor> {
	const editor = new NodeEditor<Schemes>();
	const area = new AreaPlugin<Schemes, AreaExtra>(container);
	const connection = new ConnectionPlugin<Schemes, AreaExtra>();
	const render = new SveltePlugin<Schemes, AreaExtra>();

	editor.use(area);
	area.use(connection);
	area.use(render);
	connection.addPreset(ConnectionPresets.classic.setup());
	render.addPreset(
		SveltePresets.classic.setup({
			customize: {
				// Composants custom (bandeau catégorie, résumé, badge d'exécution)
				node: () => CanvasNode as never,
				socket: () => CanvasSocket as never
			}
		})
	);

	const selection = AreaExtensions.selectableNodes(area, AreaExtensions.selector(), {
		accumulating: AreaExtensions.accumulateOnCtrl()
	});

	// Sélection au rectangle (retour test 03) : Ctrl + glisser sur le fond
	// dessine une zone qui sélectionne tous les nœuds qu'elle recouvre.
	let bandStart: { x: number; y: number } | null = null;
	let bandEl: HTMLDivElement | null = null;

	function bandUpdate(event: PointerEvent) {
		if (!bandStart || !bandEl) return;
		const x = Math.min(bandStart.x, event.clientX);
		const y = Math.min(bandStart.y, event.clientY);
		bandEl.style.left = `${x}px`;
		bandEl.style.top = `${y}px`;
		bandEl.style.width = `${Math.abs(event.clientX - bandStart.x)}px`;
		bandEl.style.height = `${Math.abs(event.clientY - bandStart.y)}px`;
	}
	function bandEnd(event: PointerEvent) {
		window.removeEventListener('pointermove', bandUpdate);
		window.removeEventListener('pointerup', bandEnd);
		const box = bandEl?.getBoundingClientRect();
		bandEl?.remove();
		bandEl = null;
		const start = bandStart;
		bandStart = null;
		if (!box || !start) return;
		// Un simple clic (zone quasi nulle) ne sélectionne rien
		if (box.width < 4 && box.height < 4) return;
		const ids = editor
			.getNodes()
			.filter((node) => {
				const el = area.nodeViews.get(node.id)?.element as HTMLElement | undefined;
				if (!el) return false;
				const r = el.getBoundingClientRect();
				return !(
					r.right < box.left ||
					r.left > box.right ||
					r.bottom < box.top ||
					r.top > box.bottom
				);
			})
			.map((node) => node.id);
		ids.forEach((id, index) => selection.select(id, index > 0));
		onSelect(ids.length === 1 ? ids[0] : null);
		void event;
	}
	container.addEventListener(
		'pointerdown',
		(event) => {
			if (!(event.ctrlKey || event.metaKey) || event.button !== 0) return;
			if ((event.target as HTMLElement | null)?.closest('.pnode')) return; // sur un nœud → Ctrl+clic normal
			event.preventDefault();
			event.stopPropagation(); // empêche le pan de l'area pendant le tracé
			bandStart = { x: event.clientX, y: event.clientY };
			bandEl = document.createElement('div');
			bandEl.style.cssText =
				'position:fixed;z-index:40;pointer-events:none;border:1px solid #6366f1;background:rgba(99,102,241,0.12);border-radius:2px;';
			document.body.appendChild(bandEl);
			bandUpdate(event);
			window.addEventListener('pointermove', bandUpdate);
			window.addEventListener('pointerup', bandEnd);
		},
		{ capture: true }
	);

	// Pendant load(), les événements nodecreated/connectioncreated ne sont pas
	// des modifications utilisateur : ne pas marquer le template « modifié ».
	let loading = false;

	// Aimantation à la grille (retour test) : les positions des nœuds
	// s'alignent sur le pas pendant le déplacement — cohérent avec la grille
	// dessinée en fond de canvas (CSS .editor-canvas).
	const GRID = 16;

	// Grille de fond (points) synchronisée avec le pan/zoom du canvas, sinon
	// l'aimantation paraîtrait décalée. Couleur via variable → suit le thème.
	function applyGrid() {
		const { x, y, k } = area.area.transform;
		const step = GRID * k;
		container.style.backgroundImage =
			'radial-gradient(var(--color-neutral-300) 1px, transparent 1px)';
		container.style.backgroundSize = `${step}px ${step}px`;
		container.style.backgroundPosition = `${x}px ${y}px`;
	}
	applyGrid();

	// Sélection → panel de propriétés ; clic sur le fond → désélection
	area.addPipe((context) => {
		if (context.type === 'nodepicked') onSelect(context.data.id);
		if (context.type === 'pointerdown' && context.data.event.target === container.firstChild) {
			onSelect(null);
		}
		if (context.type === 'nodetranslate') {
			const { x, y } = context.data.position;
			context.data.position = {
				x: Math.round(x / GRID) * GRID,
				y: Math.round(y / GRID) * GRID
			};
		}
		if (context.type === 'translated' || context.type === 'zoomed') applyGrid();
		if (
			!loading &&
			(context.type === 'nodetranslated' ||
				context.type === 'connectioncreated' ||
				context.type === 'connectionremoved')
		) {
			onChange();
		}
		return context;
	});
	editor.addPipe((context) => {
		// Garde-fous de câblage (retour test 06) : on ne branche rien AVANT un
		// nœud en lecture, ni APRÈS un nœud en écriture. Le chargement d'un
		// graphe existant n'est pas filtré (les pipelines déjà tracés restent).
		if (context.type === 'connectioncreate' && !loading) {
			const link = context.data;
			const source = editor.getNode(link.source) as PipelineNode | undefined;
			const target = editor.getNode(link.target) as PipelineNode | undefined;
			if (source && connectorDirection(source) === 'write') {
				onReject?.('write_output');
				return;
			}
			if (target && connectorDirection(target) === 'read') {
				onReject?.('read_input');
				return;
			}
		}
		if (!loading && (context.type === 'nodecreated' || context.type === 'noderemoved')) {
			onChange();
		}
		return context;
	});

	let counter = 0;

	async function load(graph: TemplateGraph, options?: { fit?: boolean }) {
		loading = true;
		try {
			await editor.clear();
			let index = 0;
			for (const node of graph.nodes ?? []) {
				const pipelineNode = new PipelineNode(node.type, { ...(node.config ?? {}) }, node.id);
				pipelineNode.errorHandling = node.error_handling;
				await editor.addNode(pipelineNode);
				// Sans position (graphe écrit en JSON / via l'API) : étaler en
				// ligne au lieu d'empiler tous les nœuds au même endroit.
				const position = node.position ?? { x: 64 + index * 256, y: 128 };
				await area.translate(pipelineNode.id, position);
				index += 1;
			}
			for (const edge of graph.edges ?? []) {
				const source = editor.getNode(edge.source);
				const target = editor.getNode(edge.target);
				if (!source || !target) continue;
				const sourcePort = edge.source_port ?? 'output';
				const targetPort = edge.target_port ?? 'input';
				if (!source.outputs[sourcePort] || !target.inputs[targetPort]) continue;
				await editor.addConnection(
					new ClassicPreset.Connection(source, sourcePort, target, targetPort)
				);
			}
			if (options?.fit !== false) {
				await AreaExtensions.zoomAt(area, editor.getNodes());
			}
		} finally {
			loading = false;
		}
	}

	function serialize(): { nodes: TemplateNode[]; edges: TemplateEdge[] } {
		const nodes: TemplateNode[] = (editor.getNodes() as PipelineNode[]).map((node) => {
			const view = area.nodeViews.get(node.id);
			const entry: TemplateNode = {
				id: node.id,
				type: node.nodeType,
				position: view
					? { x: Math.round(view.position.x), y: Math.round(view.position.y) }
					: undefined,
				config: node.config
			};
			if (node.errorHandling && Object.keys(node.errorHandling).length > 0) {
				entry.error_handling = node.errorHandling;
			}
			return entry;
		});
		const edges: TemplateEdge[] = editor.getConnections().map((conn) => ({
			source: conn.source,
			target: conn.target,
			source_port: conn.sourceOutput,
			target_port: conn.targetInput
		}));
		return { nodes, edges };
	}

	async function addNode(type: string, at?: { x: number; y: number }): Promise<string> {
		counter += 1;
		const short = type.split('/').pop() ?? 'node';
		const node = new PipelineNode(type, {}, `${short}_${Date.now().toString(36)}`);
		await editor.addNode(node);
		const { x, y, k } = area.area.transform;
		const rect = container.getBoundingClientRect();
		if (at) {
			// Point de dépôt (drag & drop) → coordonnées du canvas
			await area.translate(node.id, {
				x: (at.x - rect.left - x) / k - node.width / 2,
				y: (at.y - rect.top - y) / k - 20
			});
		} else {
			// Centre approximatif de la vue courante
			await area.translate(node.id, {
				x: (-x + rect.width / 2) / k - node.width / 2 + (counter % 5) * 20,
				y: (-y + rect.height / 2) / k - 50 + (counter % 5) * 20
			});
		}
		return node.id;
	}

	async function removeNode(id: string) {
		for (const conn of editor.getConnections()) {
			if (conn.source === id || conn.target === id) {
				await editor.removeConnection(conn.id);
			}
		}
		await editor.removeNode(id);
	}

	/**
	 * Aligne les sockets sur le sens lecture/écriture (retour test 06) et retire
	 * les connexions devenues invalides. Appelé au refresh (changement d'opération)
	 * et au changement de type de service.
	 */
	async function syncNodePorts(id: string) {
		const node = editor.getNode(id) as PipelineNode | undefined;
		if (!node) return;
		const ports = effectivePorts(node);
		for (const conn of editor.getConnections()) {
			const badTarget = conn.target === id && !ports.inputs.includes(conn.targetInput);
			const badSource = conn.source === id && !ports.outputs.includes(conn.sourceOutput);
			if (badTarget || badSource) await editor.removeConnection(conn.id);
		}
		for (const key of Object.keys(node.inputs)) {
			if (!ports.inputs.includes(key)) node.removeInput(key);
		}
		for (const key of ports.inputs) {
			if (!node.inputs[key]) node.addInput(key, new ClassicPreset.Input(socket, key));
		}
		for (const key of Object.keys(node.outputs)) {
			if (!ports.outputs.includes(key)) node.removeOutput(key);
		}
		for (const key of ports.outputs) {
			if (!node.outputs[key]) node.addOutput(key, new ClassicPreset.Output(socket, key));
		}
		node.height = 76 + Math.max(ports.inputs.length, ports.outputs.length, 1) * 24;
		void area.update('node', id);
	}

	/**
	 * Change le type d'un nœud en place (nœud Connexion : choix du service
	 * dans l'inspecteur). Conserve id, position et config ; réaligne label,
	 * couleur et ports — les connexions vers un port disparu sont retirées.
	 */
	async function changeNodeType(id: string, type: string) {
		const node = editor.getNode(id) as PipelineNode | undefined;
		if (!node) return;
		const def = nodeDefOrFallback(type);
		node.nodeType = type;
		node.label = def.label;
		node.accent = CATEGORIES[def.category]?.color ?? '#64748b';
		await syncNodePorts(id);
	}

	/** Redessine le nœud sans toucher aux ports (badges statut / breakpoint / issues). */
	function updateNodeView(id: string) {
		void area.update('node', id);
	}

	function refreshNode(id: string) {
		// Re-synchronise les ports si l'opération lecture/écriture a changé.
		void syncNodePorts(id);
	}

	function setNodeStatus(id: string, status: RunState['status'] | null, info?: Partial<RunState>) {
		const node = editor.getNode(id) as PipelineNode | undefined;
		if (!node) return;
		node.runState = status ? { status, ...info } : undefined;
		updateNodeView(id);
	}

	function clearStatuses() {
		for (const node of editor.getNodes()) setNodeStatus(node.id, null);
	}

	function setIssues(levels: Record<string, 'error' | 'warning'>) {
		for (const node of editor.getNodes() as PipelineNode[]) {
			const next = levels[node.id];
			if (node.issue !== next) {
				node.issue = next;
				updateNodeView(node.id);
			}
		}
	}

	function setBreakpoint(id: string, on: boolean) {
		const node = editor.getNode(id) as PipelineNode | undefined;
		if (!node) return;
		node.breakpoint = on;
		updateNodeView(id);
	}

	return {
		load,
		serialize,
		addNode,
		removeNode,
		changeNodeType,
		getSelectedIds: () =>
			editor
				.getNodes()
				.filter((node) => (node as PipelineNode & { selected?: boolean }).selected)
				.map((node) => node.id),
		getNode: (id) => editor.getNode(id) as PipelineNode | undefined,
		selectNode: (id) => void selection.select(id, false),
		refreshNode,
		setNodeStatus,
		clearStatuses,
		setBreakpoint,
		setIssues,
		fitView: () => AreaExtensions.zoomAt(area, editor.getNodes()),
		destroy: () => area.destroy()
	};
}

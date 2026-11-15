/**
 * Intégration Rete.js v2 — même stack que l’archive studio.
 * Périmètre v0 : modules I/O (connexion) + câblage.
 */

import { ClassicPreset, NodeEditor, type GetSchemes } from 'rete';
import { AreaExtensions, AreaPlugin, Drag } from 'rete-area-plugin';
import { ConnectionPlugin, Presets as ConnectionPresets } from 'rete-connection-plugin';
import { getDOMSocketPosition } from 'rete-render-utils';
import { Presets as SveltePresets, SveltePlugin, type SvelteArea2D } from 'rete-svelte-plugin/5';

import {
	connectionMode,
	connectionPorts,
	isModuleKind,
	moduleDef,
	switchOutputPorts,
	ioReadOutputPorts,
	type ModuleKind
} from './catalog';
import CanvasNode from './CanvasNode.svelte';
import CanvasSocket from './CanvasSocket.svelte';
import { rejectWireMessage } from './wireRules';

export type GraphNode = {
	id: string;
	type: ModuleKind;
	position?: { x: number; y: number };
	config?: Record<string, unknown>;
};

export type GraphEdge = {
	source: string;
	target: string;
	source_port?: string;
	target_port?: string;
};

export type FlowGraphSettings = {
	max_archived_logs?: number;
};

export type FlowGraphDoc = {
	nodes: GraphNode[];
	edges: GraphEdge[];
	settings?: FlowGraphSettings;
};

const socket = new ClassicPreset.Socket('data');

export class FlowEditorNode extends ClassicPreset.Node {
	width = 180;
	height = 108;
	nodeType: ModuleKind;
	config: Record<string, unknown>;
	accent: string;

	constructor(type: ModuleKind, config: Record<string, unknown> = {}, id?: string) {
		const def = moduleDef(type);
		super(def.label);
		if (id) this.id = id;
		this.nodeType = type;
		this.config = config;
		this.accent = type === 'connection'
			? connectionMode(config) === 'write'
				? '#c45c26'
				: def.accent
			: def.accent;
		if (config.label) this.label = String(config.label);
		const ports =
			type === 'connection'
				? connectionPorts(connectionMode(config))
				: { inputs: def.inputs, outputs: def.outputs };
		for (const name of ports.inputs) {
			this.addInput(name, new ClassicPreset.Input(socket, name));
		}
		const xlsxPorts = ioReadOutputPorts(type, config);
		const outputs =
			type === 'switch'
				? switchOutputPorts(config.cases)
				: xlsxPorts ?? ports.outputs;
		for (const name of outputs) {
			this.addOutput(name, new ClassicPreset.Output(socket, name));
		}
		const rows = Math.max(ports.inputs.length, outputs.length, 1);
		// Taille homogène ; switch / if_else / join plus hauts via catalog.height.
		this.height = def.height ?? Math.max(108, 72 + rows * 18);
	}

	desiredOutputs(): string[] {
		if (this.nodeType === 'switch') return switchOutputPorts(this.config.cases);
		const xlsxPorts = ioReadOutputPorts(this.nodeType, this.config);
		if (xlsxPorts) return xlsxPorts;
		if (this.nodeType === 'connection') {
			return connectionPorts(connectionMode(this.config)).outputs;
		}
		return moduleDef(this.nodeType).outputs;
	}

	desiredInputs(): string[] {
		if (this.nodeType === 'connection') {
			return connectionPorts(connectionMode(this.config)).inputs;
		}
		return moduleDef(this.nodeType).inputs;
	}
}

type BaseNode = ClassicPreset.Node;
type Connection = ClassicPreset.Connection<BaseNode, BaseNode>;
type Schemes = GetSchemes<BaseNode, Connection>;
type AreaExtra = SvelteArea2D<Schemes>;

export type FlowEditor = {
	load(graph: FlowGraphDoc, options?: { fit?: boolean }): Promise<void>;
	serialize(): FlowGraphDoc;
	setSettings(settings: FlowGraphSettings | undefined): void;
	getSettings(): FlowGraphSettings | undefined;
	addNode(type: ModuleKind, at?: { x: number; y: number }): Promise<string>;
	addNodeClone(
		type: ModuleKind,
		config: Record<string, unknown>,
		position?: { x: number; y: number }
	): Promise<string>;
	duplicateNode(id: string): Promise<string | null>;
	removeNode(id: string): Promise<void>;
	getNode(id: string): FlowEditorNode | undefined;
	getNodePosition(id: string): { x: number; y: number } | null;
	getConnections(): Array<{
		source: string;
		target: string;
		sourceOutput?: string;
		targetInput?: string;
	}>;
	/** Relie source→cible sur les ports par défaut ; false si refusé / impossible. */
	connectNodes(sourceId: string, targetId: string): Promise<boolean>;
	/** Cibles acceptant une entrée depuis la sortie primaire de `sourceId`. */
	listLinkCandidates(sourceId: string): string[];
	selectNode(id: string): void;
	/** Ids des nœuds actuellement sélectionnés (multi-select). */
	getSelectedIds(): string[];
	/** Ids triés lecture (haut→bas, gauche→droite) pour navigation clavier. */
	listNodeIdsOrdered(): string[];
	/** Sélectionne le nœud voisin dans la direction (cycle). */
	selectAdjacent(fromId: string | null, dir: 'left' | 'right' | 'up' | 'down'): string | null;
	/** Voisin directionnel parmi `candidateIds` (sans changer la sélection). */
	findAdjacentAmong(
		candidateIds: string[],
		fromId: string | null,
		dir: 'left' | 'right' | 'up' | 'down'
	): string | null;
	/** Déplace un nœud (nudge clavier). */
	nudgeNode(id: string, dx: number, dy: number): Promise<void>;
	selectAll(): Promise<void>;
	clearSelection(): Promise<void>;
	refreshNode(id: string): void;
	/** Aligne les ports de sortie (switch) sur `config.cases`. */
	syncNodePorts(id: string): Promise<void>;
	fitView(): Promise<void>;
	/** Zoom 100 % + centre le graphe dans le viewport. */
	resetView(): Promise<void>;
	getZoom(): number;
	destroy(): void;
};

/** Accepte l’ancien format (kind/x/y/label) et le format Rete (type/position/config). */
export function normalizeGraph(raw: unknown): FlowGraphDoc {
	const doc = (raw && typeof raw === 'object' ? raw : {}) as {
		nodes?: unknown[];
		edges?: unknown[];
		settings?: FlowGraphSettings;
	};
	const nodes: GraphNode[] = [];
	for (const item of Array.isArray(doc.nodes) ? doc.nodes : []) {
		if (!item || typeof item !== 'object') continue;
		const n = item as Record<string, unknown>;
		const rawType = String(n.type ?? n.kind ?? 'source');
		const type: ModuleKind = isModuleKind(rawType)
			? rawType
			: rawType === 'target'
				? 'target'
				: 'source';
		const id = String(n.id ?? `${type}_${crypto.randomUUID().slice(0, 8)}`);
		const position =
			n.position && typeof n.position === 'object'
				? {
						x: Number((n.position as { x?: number }).x) || 0,
						y: Number((n.position as { y?: number }).y) || 0
					}
				: {
						x: Number(n.x) || 0,
						y: Number(n.y) || 0
					};
		const config =
			n.config && typeof n.config === 'object'
				? { ...(n.config as Record<string, unknown>) }
				: {};
		if (n.label && !config.label) config.label = String(n.label);
		nodes.push({ id, type, position, config });
	}

	const edges: GraphEdge[] = [];
	for (const item of Array.isArray(doc.edges) ? doc.edges : []) {
		if (!item || typeof item !== 'object') continue;
		const e = item as Record<string, unknown>;
		if (!e.source || !e.target) continue;
		const sourcePort = e.source_port
			? String(e.source_port)
			: e.sourceOutput
				? String(e.sourceOutput)
				: 'output';
		const targetPort = e.target_port
			? String(e.target_port)
			: e.targetInput
				? String(e.targetInput)
				: 'input';
		edges.push({
			source: String(e.source),
			target: String(e.target),
			source_port: sourcePort,
			target_port: targetPort
		});
	}

	const settings =
		doc.settings && typeof doc.settings === 'object' ? { ...doc.settings } : undefined;
	return { nodes, edges, settings };
}

export async function createFlowEditor(
	container: HTMLElement,
	onSelect: (nodeId: string | null) => void,
	onChange: () => void,
	onWireReject?: (message: string) => void,
	onZoom?: (zoom: number) => void
): Promise<FlowEditor> {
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
			// Ancrage DOM sans transform CSS (offsetLeft fiable).
			socketPositionWatcher: getDOMSocketPosition(),
			customize: {
				node: () => CanvasNode as never,
				socket: () => CanvasSocket as never
			}
		})
	);

	const selector = AreaExtensions.selector();
	const selection = AreaExtensions.selectableNodes(area, selector, {
		accumulating: AreaExtensions.accumulateOnCtrl()
	});

	const ZOOM_MIN = 0.5;
	const ZOOM_MAX = 2;
	AreaExtensions.restrictor(area, {
		scaling: { min: ZOOM_MIN, max: ZOOM_MAX }
	});

	// Shift+glisser = zone de sélection ; pan souris inchangé sans Shift.
	area.area.setDragHandler(
		new Drag({
			down: (e) => {
				if (e.shiftKey) return false;
				if (e.pointerType === 'mouse' && e.button !== 0) return false;
				return true;
			},
			move: () => true
		})
	);

	const marqueeEl = document.createElement('div');
	marqueeEl.className = 'bf-marquee';
	marqueeEl.setAttribute('aria-hidden', 'true');
	Object.assign(marqueeEl.style, {
		position: 'absolute',
		display: 'none',
		pointerEvents: 'none',
		border: '1px solid var(--accent, #0f6e56)',
		background: 'color-mix(in srgb, var(--accent, #0f6e56) 14%, transparent)',
		zIndex: '40',
		borderRadius: '4px'
	});
	// Ne pas écraser le CSS (.canvas = absolute inset 0) : relative inline
	// collapserait la hauteur (enfants Rete en absolute) → modules invisibles.
	container.appendChild(marqueeEl);

	type MarqueeState = {
		pointerId: number;
		x0: number;
		y0: number;
		x1: number;
		y1: number;
	};
	let marquee: MarqueeState | null = null;
	const marqueeCleanups: Array<() => void> = [];

	function paintMarquee() {
		if (!marquee) {
			marqueeEl.style.display = 'none';
			return;
		}
		const left = Math.min(marquee.x0, marquee.x1);
		const top = Math.min(marquee.y0, marquee.y1);
		const width = Math.abs(marquee.x1 - marquee.x0);
		const height = Math.abs(marquee.y1 - marquee.y0);
		marqueeEl.style.display = 'block';
		marqueeEl.style.left = `${left}px`;
		marqueeEl.style.top = `${top}px`;
		marqueeEl.style.width = `${width}px`;
		marqueeEl.style.height = `${height}px`;
	}

	function isBackgroundTarget(target: EventTarget | null): boolean {
		if (!(target instanceof Element)) return false;
		if (target === container || target === marqueeEl) return true;
		if (target === area.area.content.holder) return true;
		for (const view of area.nodeViews.values()) {
			if (view.element.contains(target)) return false;
		}
		return true;
	}

	function getSelectedIds(): string[] {
		return Array.from(selector.entities.values())
			.filter((e) => e.label === 'node')
			.map((e) => e.id);
	}

	async function selectAll() {
		await selector.unselectAll();
		for (const node of editor.getNodes()) {
			await selection.select(node.id, true);
		}
		const ids = getSelectedIds();
		onSelect(ids.length ? ids[ids.length - 1]! : null);
	}

	async function clearSelection() {
		await selector.unselectAll();
		onSelect(null);
	}

	async function applyMarqueeSelection(accumulate: boolean) {
		if (!marquee) return;
		const left = Math.min(marquee.x0, marquee.x1);
		const top = Math.min(marquee.y0, marquee.y1);
		const right = Math.max(marquee.x0, marquee.x1);
		const bottom = Math.max(marquee.y0, marquee.y1);
		if (right - left < 4 && bottom - top < 4) return;

		if (!accumulate) await selector.unselectAll();

		const hits: string[] = [];
		for (const node of editor.getNodes()) {
			const view = area.nodeViews.get(node.id);
			if (!view) continue;
			const rect = view.element.getBoundingClientRect();
			const cRect = container.getBoundingClientRect();
			const nLeft = rect.left - cRect.left;
			const nTop = rect.top - cRect.top;
			const nRight = nLeft + rect.width;
			const nBottom = nTop + rect.height;
			const overlap =
				nLeft < right && nRight > left && nTop < bottom && nBottom > top;
			if (overlap) hits.push(node.id);
		}
		for (const id of hits) {
			await selection.select(id, true);
		}
		onSelect(hits.length ? hits[hits.length - 1]! : accumulate ? getSelectedIds().at(-1) ?? null : null);
	}

	function onMarqueeDown(e: PointerEvent) {
		if (!e.shiftKey || e.button !== 0) return;
		if (!isBackgroundTarget(e.target)) return;
		e.preventDefault();
		e.stopPropagation();
		const cRect = container.getBoundingClientRect();
		marquee = {
			pointerId: e.pointerId,
			x0: e.clientX - cRect.left,
			y0: e.clientY - cRect.top,
			x1: e.clientX - cRect.left,
			y1: e.clientY - cRect.top
		};
		container.setPointerCapture(e.pointerId);
		paintMarquee();
	}

	function onMarqueeMove(e: PointerEvent) {
		if (!marquee || e.pointerId !== marquee.pointerId) return;
		const cRect = container.getBoundingClientRect();
		marquee.x1 = e.clientX - cRect.left;
		marquee.y1 = e.clientY - cRect.top;
		paintMarquee();
	}

	async function onMarqueeUp(e: PointerEvent) {
		if (!marquee || e.pointerId !== marquee.pointerId) return;
		const accumulate = e.ctrlKey || e.metaKey;
		try {
			container.releasePointerCapture(e.pointerId);
		} catch {
			/* already released */
		}
		await applyMarqueeSelection(accumulate);
		marquee = null;
		paintMarquee();
	}

	container.addEventListener('pointerdown', onMarqueeDown, true);
	window.addEventListener('pointermove', onMarqueeMove);
	window.addEventListener('pointerup', onMarqueeUp);
	window.addEventListener('pointercancel', onMarqueeUp);
	marqueeCleanups.push(() => {
		container.removeEventListener('pointerdown', onMarqueeDown, true);
		window.removeEventListener('pointermove', onMarqueeMove);
		window.removeEventListener('pointerup', onMarqueeUp);
		window.removeEventListener('pointercancel', onMarqueeUp);
		marqueeEl.remove();
	});

	let loading = false;
	const GRID = 16;

	function applyGrid() {
		const { x, y, k } = area.area.transform;
		const step = GRID * k;
		container.style.backgroundImage =
			'radial-gradient(color-mix(in srgb, #9aa89f 55%, transparent) 1px, transparent 1px)';
		container.style.backgroundSize = `${step}px ${step}px`;
		container.style.backgroundPosition = `${x}px ${y}px`;
	}
	applyGrid();

	area.addPipe((context) => {
		if (context.type === 'nodepicked') onSelect(context.data.id);
		if (context.type === 'pointerdown' && context.data.event.target === container.firstChild) {
			onSelect(null);
		}
		if (context.type === 'zoomed') emitZoom();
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
		if (context.type === 'connectioncreate' && !loading) {
			const link = context.data;
			const source = editor.getNode(link.source) as FlowEditorNode | undefined;
			const target = editor.getNode(link.target) as FlowEditorNode | undefined;
			const existing = editor.getConnections().map((c) => ({
				source: c.source,
				target: c.target,
				sourceOutput: String(c.sourceOutput ?? ''),
				targetInput: String(c.targetInput ?? '')
			}));
			const message = rejectWireMessage(
				source
					? {
							id: source.id,
							nodeType: source.nodeType,
							outputs: source.outputs as Record<string, unknown>,
							inputs: source.inputs as Record<string, unknown>,
							config: source.config
						}
					: undefined,
				target
					? {
							id: target.id,
							nodeType: target.nodeType,
							outputs: target.outputs as Record<string, unknown>,
							inputs: target.inputs as Record<string, unknown>,
							config: target.config
						}
					: undefined,
				{
					source: link.source,
					target: link.target,
					sourceOutput: String(link.sourceOutput ?? ''),
					targetInput: String(link.targetInput ?? '')
				},
				existing
			);
			if (message) {
				onWireReject?.(message);
				return undefined;
			}
		}
		if (!loading && (context.type === 'nodecreated' || context.type === 'noderemoved')) {
			onChange();
		}
		return context;
	});

	let counter = 0;
	let graphSettings: FlowGraphSettings | undefined;

	async function load(graph: FlowGraphDoc, options?: { fit?: boolean }) {
		loading = true;
		try {
			await editor.clear();
			graphSettings = graph.settings ? { ...graph.settings } : undefined;
			let index = 0;
			for (const node of graph.nodes ?? []) {
				const type: ModuleKind = isModuleKind(node.type) ? node.type : 'source';
				const editorNode = new FlowEditorNode(type, { ...(node.config ?? {}) }, node.id);
				await editor.addNode(editorNode);
				const mode =
					type === 'connection' ? connectionMode(node.config) : null;
				const position = node.position ?? {
					x:
						80 +
						(type === 'target' || mode === 'write'
							? 320
							: type === 'source' || mode === 'read'
								? 0
								: 160),
					y: 80 + index * 110
				};
				await area.translate(editorNode.id, position);
				index += 1;
			}
			for (const edge of graph.edges ?? []) {
				const source = editor.getNode(edge.source) as FlowEditorNode | undefined;
				const target = editor.getNode(edge.target) as FlowEditorNode | undefined;
				if (!source || !target) continue;
				const sourcePort =
					edge.source_port && source.outputs[edge.source_port]
						? edge.source_port
						: Object.keys(source.outputs)[0];
				const targetPort =
					edge.target_port && target.inputs[edge.target_port]
						? edge.target_port
						: Object.keys(target.inputs)[0];
				if (!sourcePort || !targetPort) continue;
				if (!source.outputs[sourcePort] || !target.inputs[targetPort]) continue;
				await editor.addConnection(
					new ClassicPreset.Connection(
						source,
						sourcePort,
						target,
						targetPort
					) as never
				);
			}
			if (options?.fit !== false && editor.getNodes().length > 0) {
				await fitView();
			}
		} finally {
			loading = false;
		}
	}

	function emitZoom() {
		onZoom?.(area.area.transform.k);
	}

	async function waitForContainerSize(attempts = 12): Promise<boolean> {
		for (let i = 0; i < attempts; i += 1) {
			if (container.clientWidth > 0 && container.clientHeight > 0) return true;
			await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
		}
		return container.clientWidth > 0 && container.clientHeight > 0;
	}

	async function centerAtZoom(k: number) {
		const ready = await waitForContainerSize();
		if (!ready) return;
		const zoom = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, k));
		const nodes = editor.getNodes();
		const w = container.clientWidth;
		const h = container.clientHeight;
		if (nodes.length === 0) {
			await area.area.zoom(zoom, 0, 0);
			await area.area.translate(w / 2, h / 2);
			applyGrid();
			emitZoom();
			return;
		}
		const box = AreaExtensions.getBoundingBox(area, nodes);
		await area.area.zoom(zoom, 0, 0);
		await area.area.translate(w / 2 - box.center.x * zoom, h / 2 - box.center.y * zoom);
		applyGrid();
		emitZoom();
	}

	async function fitView() {
		const ready = await waitForContainerSize();
		if (!ready) return;
		const nodes = editor.getNodes();
		if (nodes.length === 0) {
			await centerAtZoom(1);
			return;
		}
		const box = AreaExtensions.getBoundingBox(area, nodes);
		const w = container.clientWidth;
		const h = container.clientHeight;
		if (box.width <= 0 || box.height <= 0) {
			await centerAtZoom(1);
			return;
		}
		const scale = 0.9;
		const raw = Math.min((h / box.height) * scale, (w / box.width) * scale, 1);
		await centerAtZoom(raw);
	}

	/** Range les modules en colonnes selon le graphe (sources → cibles). */
	async function arrangeInSequence() {
		const nodes = editor.getNodes() as FlowEditorNode[];
		if (nodes.length === 0) return;

		const ids = nodes.map((n) => n.id);
		const idSet = new Set(ids);
		const outgoing = new Map<string, string[]>();
		const remainingIn = new Map<string, number>();
		for (const id of ids) {
			outgoing.set(id, []);
			remainingIn.set(id, 0);
		}
		for (const conn of editor.getConnections()) {
			if (!idSet.has(conn.source) || !idSet.has(conn.target)) continue;
			if (conn.source === conn.target) continue;
			outgoing.get(conn.source)!.push(conn.target);
			remainingIn.set(conn.target, (remainingIn.get(conn.target) ?? 0) + 1);
		}

		const reading = new Map(
			nodesOrderedByReading().map((n, i) => [n.id, i] as const)
		);
		const byReading = (a: string, b: string) =>
			(reading.get(a) ?? 0) - (reading.get(b) ?? 0);

		const layerOf = new Map<string, number>();
		const queue = ids
			.filter((id) => (remainingIn.get(id) ?? 0) === 0)
			.sort(byReading);
		for (const id of queue) layerOf.set(id, 0);

		let qi = 0;
		while (qi < queue.length) {
			const id = queue[qi++]!;
			const layer = layerOf.get(id) ?? 0;
			for (const next of outgoing.get(id) ?? []) {
				layerOf.set(next, Math.max(layerOf.get(next) ?? 0, layer + 1));
				const left = (remainingIn.get(next) ?? 1) - 1;
				remainingIn.set(next, left);
				if (left === 0) queue.push(next);
			}
		}

		const maxLayer = Math.max(0, ...[...layerOf.values()]);
		for (const id of ids) {
			if (!layerOf.has(id)) layerOf.set(id, maxLayer + 1);
		}

		const layers = new Map<number, string[]>();
		for (const id of ids) {
			const layer = layerOf.get(id) ?? 0;
			const list = layers.get(layer) ?? [];
			list.push(id);
			layers.set(layer, list);
		}
		for (const list of layers.values()) list.sort(byReading);

		const gapX = GRID * 5;
		const gapY = GRID * 3;
		const originX = GRID * 2;
		const originY = GRID * 2;
		const colWidth = Math.max(...nodes.map((n) => n.width), 180);

		const wasLoading = loading;
		loading = true;
		try {
			const sortedLayers = [...layers.keys()].sort((a, b) => a - b);
			for (const layer of sortedLayers) {
				const list = layers.get(layer) ?? [];
				let y = originY;
				const x = originX + layer * (colWidth + gapX);
				for (const id of list) {
					const node = editor.getNode(id) as FlowEditorNode | undefined;
					await area.translate(id, { x, y });
					y += (node?.height ?? 108) + gapY;
				}
			}
		} finally {
			loading = wasLoading;
		}

		onChange();
		await fitView();
	}

	async function resetView() {
		await centerAtZoom(1);
	}

	function serialize(): FlowGraphDoc {
		const nodes: GraphNode[] = (editor.getNodes() as FlowEditorNode[]).map((node) => {
			const view = area.nodeViews.get(node.id);
			return {
				id: node.id,
				type: node.nodeType,
				position: view
					? { x: Math.round(view.position.x), y: Math.round(view.position.y) }
					: undefined,
				config: node.config
			};
		});
		const edges: GraphEdge[] = editor.getConnections().map((conn) => ({
			source: conn.source,
			target: conn.target,
			source_port: conn.sourceOutput,
			target_port: conn.targetInput
		}));
		return { nodes, edges, settings: graphSettings ? { ...graphSettings } : undefined };
	}

	async function addNode(type: ModuleKind, at?: { x: number; y: number }): Promise<string> {
		counter += 1;
		const def = moduleDef(type);
		const node = new FlowEditorNode(
			type,
			{ label: `${def.label} ${counter}` },
			`${type}_${Date.now().toString(36)}`
		);
		await editor.addNode(node);
		const { x, y, k } = area.area.transform;
		const rect = container.getBoundingClientRect();
		if (at) {
			await area.translate(node.id, {
				x: (at.x - rect.left - x) / k - node.width / 2,
				y: (at.y - rect.top - y) / k - 20
			});
		} else {
			await area.translate(node.id, {
				x: (-x + rect.width / 2) / k - node.width / 2 + (counter % 5) * 20,
				y: (-y + rect.height / 2) / k - 50 + (counter % 5) * 20
			});
		}
		return node.id;
	}

	async function addNodeClone(
		type: ModuleKind,
		config: Record<string, unknown>,
		position?: { x: number; y: number }
	): Promise<string> {
		counter += 1;
		const node = new FlowEditorNode(type, { ...config }, `${type}_${Date.now().toString(36)}`);
		await editor.addNode(node);
		if (position) {
			await area.translate(node.id, position);
		} else {
			const { x, y, k } = area.area.transform;
			const rect = container.getBoundingClientRect();
			await area.translate(node.id, {
				x: (-x + rect.width / 2) / k - node.width / 2 + 24,
				y: (-y + rect.height / 2) / k - 40 + 24
			});
		}
		return node.id;
	}

	function cloneConfig(config: Record<string, unknown>): Record<string, unknown> {
		try {
			return JSON.parse(JSON.stringify(config ?? {})) as Record<string, unknown>;
		} catch {
			return { ...(config ?? {}) };
		}
	}

	async function duplicateNode(id: string): Promise<string | null> {
		const source = editor.getNode(id) as FlowEditorNode | undefined;
		if (!source) return null;
		const view = area.nodeViews.get(id);
		const pos = view?.position ?? { x: 80, y: 80 };
		const label = String(source.config?.label ?? source.label);
		const config = {
			...cloneConfig(source.config ?? {}),
			label: `${label} (copie)`
		};
		return addNodeClone(source.nodeType, config, { x: pos.x + 56, y: pos.y + 56 });
	}

	async function removeNode(id: string) {
		for (const conn of editor.getConnections()) {
			if (conn.source === id || conn.target === id) {
				await editor.removeConnection(conn.id);
			}
		}
		await editor.removeNode(id);
	}

	function nodesOrderedByReading(): Array<{ id: string; x: number; y: number }> {
		const nodes = [...editor.getNodes()].map((n) => {
			const pos = area.nodeViews.get(n.id)?.position ?? { x: 0, y: 0 };
			return { id: n.id, x: pos.x, y: pos.y };
		});
		nodes.sort((a, b) => a.y - b.y || a.x - b.x);
		return nodes;
	}

	function findAdjacentAmong(
		candidateIds: string[],
		fromId: string | null,
		dir: 'left' | 'right' | 'up' | 'down'
	): string | null {
		const allow = new Set(candidateIds);
		const ordered = nodesOrderedByReading().filter((n) => allow.has(n.id));
		if (ordered.length === 0) return null;
		const idx = fromId ? ordered.findIndex((n) => n.id === fromId) : -1;
		const cur =
			idx >= 0
				? ordered[idx]!
				: fromId
					? (() => {
							const pos = area.nodeViews.get(fromId)?.position ?? { x: 0, y: 0 };
							return { id: fromId, x: pos.x, y: pos.y };
						})()
					: ordered[0]!;
		let best: (typeof ordered)[0] | null = null;
		let bestScore = Number.POSITIVE_INFINITY;
		for (const n of ordered) {
			if (n.id === cur.id) continue;
			const dx = n.x - cur.x;
			const dy = n.y - cur.y;
			let ok = false;
			let score = 0;
			if (dir === 'right') {
				ok = dx > 8;
				score = dx + Math.abs(dy) * 2;
			} else if (dir === 'left') {
				ok = dx < -8;
				score = -dx + Math.abs(dy) * 2;
			} else if (dir === 'down') {
				ok = dy > 8;
				score = dy + Math.abs(dx) * 2;
			} else {
				ok = dy < -8;
				score = -dy + Math.abs(dx) * 2;
			}
			if (!ok) continue;
			if (score < bestScore) {
				bestScore = score;
				best = n;
			}
		}
		if (!best) {
			if (ordered.length === 0) return null;
			const i = idx >= 0 ? idx : 0;
			const next =
				dir === 'left' || dir === 'up'
					? ordered[(i - 1 + ordered.length) % ordered.length]!
					: ordered[(i + 1) % ordered.length]!;
			best = next;
		}
		return best.id;
	}

	function mappedConnections() {
		return editor.getConnections().map((conn) => ({
			source: conn.source,
			target: conn.target,
			sourceOutput: String(conn.sourceOutput ?? ''),
			targetInput: String(conn.targetInput ?? '')
		}));
	}

	function listLinkCandidates(sourceId: string): string[] {
		const source = editor.getNode(sourceId) as FlowEditorNode | undefined;
		if (!source) return [];
		const sourcePort = Object.keys(source.outputs)[0];
		if (!sourcePort) return [];
		const existing = mappedConnections();
		const sourceWire = {
			id: source.id,
			nodeType: source.nodeType,
			outputs: source.outputs as Record<string, unknown>,
			inputs: source.inputs as Record<string, unknown>,
			config: source.config
		};
		const allowed: string[] = [];
		for (const n of editor.getNodes()) {
			if (n.id === sourceId) continue;
			const target = n as FlowEditorNode;
			const targetPort = Object.keys(target.inputs)[0];
			if (!targetPort) continue;
			const message = rejectWireMessage(
				sourceWire,
				{
					id: target.id,
					nodeType: target.nodeType,
					outputs: target.outputs as Record<string, unknown>,
					inputs: target.inputs as Record<string, unknown>,
					config: target.config
				},
				{ source: sourceId, target: target.id, sourceOutput: sourcePort, targetInput: targetPort },
				existing
			);
			if (!message) allowed.push(target.id);
		}
		const order = new Set(allowed);
		return nodesOrderedByReading()
			.map((n) => n.id)
			.filter((id) => order.has(id));
	}

	async function connectNodes(sourceId: string, targetId: string): Promise<boolean> {
		const source = editor.getNode(sourceId) as FlowEditorNode | undefined;
		const target = editor.getNode(targetId) as FlowEditorNode | undefined;
		if (!source || !target) return false;
		const sourcePort = Object.keys(source.outputs)[0];
		const targetPort = Object.keys(target.inputs)[0];
		if (!sourcePort || !targetPort) return false;
		if (!source.outputs[sourcePort] || !target.inputs[targetPort]) return false;
		const before = editor.getConnections().length;
		await editor.addConnection(
			new ClassicPreset.Connection(source, sourcePort, target, targetPort) as never
		);
		return editor.getConnections().length > before;
	}

	return {
		load,
		serialize,
		setSettings: (settings) => {
			graphSettings = settings ? { ...settings } : undefined;
		},
		getSettings: () => (graphSettings ? { ...graphSettings } : undefined),
		addNode,
		addNodeClone,
		duplicateNode,
		removeNode,
		getNode: (id) => editor.getNode(id) as FlowEditorNode | undefined,
		getNodePosition: (id) => {
			const view = area.nodeViews.get(id);
			return view ? { x: view.position.x, y: view.position.y } : null;
		},
		getConnections: () => mappedConnections(),
		connectNodes,
		listLinkCandidates,
		selectNode: (id) => void selection.select(id, false),
		getSelectedIds,
		listNodeIdsOrdered: () => nodesOrderedByReading().map((n) => n.id),
		selectAdjacent: (fromId, dir) => {
			const next = findAdjacentAmong(
				nodesOrderedByReading().map((n) => n.id),
				fromId,
				dir
			);
			if (!next) return null;
			void selection.select(next, false);
			return next;
		},
		findAdjacentAmong,
		nudgeNode: async (id, dx, dy) => {
			const view = area.nodeViews.get(id);
			if (!view) return;
			await area.translate(id, { x: view.position.x + dx, y: view.position.y + dy });
		},
		selectAll,
		clearSelection,
		refreshNode: (id) => void area.update('node', id),
		syncNodePorts: async (id) => {
			const node = editor.getNode(id) as FlowEditorNode | undefined;
			if (!node) return;
			const desiredOut = node.desiredOutputs();
			const desiredIn = node.desiredInputs();
			const currentOut = Object.keys(node.outputs);
			const currentIn = Object.keys(node.inputs);
			const outRemove = currentOut.filter((p) => !desiredOut.includes(p));
			const outAdd = desiredOut.filter((p) => !currentOut.includes(p));
			const inRemove = currentIn.filter((p) => !desiredIn.includes(p));
			const inAdd = desiredIn.filter((p) => !currentIn.includes(p));
			if (
				outRemove.length === 0 &&
				outAdd.length === 0 &&
				inRemove.length === 0 &&
				inAdd.length === 0
			) {
				if (node.nodeType === 'connection') {
					node.accent =
						connectionMode(node.config) === 'write' ? '#c45c26' : moduleDef('connection').accent;
				}
				const rows = Math.max(desiredIn.length, desiredOut.length, 1);
				node.height = moduleDef(node.nodeType).height ?? 72 + rows * 20;
				await area.update('node', id);
				return;
			}
			for (const conn of [...editor.getConnections()]) {
				if (conn.source === id && outRemove.includes(conn.sourceOutput)) {
					await editor.removeConnection(conn.id);
				}
				if (conn.target === id && inRemove.includes(conn.targetInput)) {
					await editor.removeConnection(conn.id);
				}
			}
			for (const port of outRemove) {
				node.removeOutput(port);
			}
			for (const port of outAdd) {
				node.addOutput(port, new ClassicPreset.Output(socket, port));
			}
			for (const port of inRemove) {
				node.removeInput(port);
			}
			for (const port of inAdd) {
				node.addInput(port, new ClassicPreset.Input(socket, port));
			}
			if (node.nodeType === 'connection') {
				node.accent =
					connectionMode(node.config) === 'write' ? '#c45c26' : moduleDef('connection').accent;
			}
			const rows = Math.max(desiredIn.length, desiredOut.length, 1);
			node.height = moduleDef(node.nodeType).height ?? 72 + rows * 20;
			await area.update('node', id);
		},
		fitView,
		resetView,
		arrangeInSequence,
		getZoom: () => area.area.transform.k,
		destroy: () => {
			for (const clean of marqueeCleanups) clean();
			area.destroy();
		}
	};
}

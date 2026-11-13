import { get, writable } from 'svelte/store';

import type { Flow } from '#lib/api/types.js';

export type OpenFlowTab = {
	id: string;
	name: string;
	dirty: boolean;
};

export type OpenFlowsState = {
	tabs: OpenFlowTab[];
	activeId: string | null;
};

/** Graphe sérialisé (aligné rete.FlowGraphDoc, sans importer Rete ici). */
export type FlowGraphSnapshot = {
	nodes: Array<{
		id: string;
		type: string;
		position?: { x: number; y: number };
		config?: Record<string, unknown>;
	}>;
	edges: Array<{
		source: string;
		target: string;
		source_port?: string;
		target_port?: string;
	}>;
	settings?: { max_archived_logs?: number };
};

const META_KEY = 'borderflow.open-flows';
const DRAFTS_KEY = 'borderflow.open-flow-drafts';

/** Snapshots : mémoire + sessionStorage (survit au F5). */
const snapshots = new Map<string, FlowGraphSnapshot>();
/** Meta + graphe API/local — survit à la navigation hors `/flows/[id]`. */
const flowCache = new Map<string, Flow>();

let editorWarm: Promise<unknown> | null = null;

function graphSnapshot(graph: Flow['graph'] | undefined): FlowGraphSnapshot {
	const nodes = Array.isArray(graph?.nodes) ? graph.nodes : [];
	const edges = Array.isArray(graph?.edges) ? graph.edges : [];
	return {
		nodes: nodes.map((n) => ({
			id: String(n.id),
			type: String(n.type),
			position: n.position,
			config: n.config
		})),
		edges: edges.map((e) => ({
			source: e.source,
			target: e.target,
			source_port: e.source_port,
			target_port: e.target_port
		})),
		settings: graph?.settings
	};
}

function isSnapshot(value: unknown): value is FlowGraphSnapshot {
	if (!value || typeof value !== 'object') return false;
	const v = value as FlowGraphSnapshot;
	return Array.isArray(v.nodes) && Array.isArray(v.edges);
}

function readDraftsFromSession(): void {
	if (typeof sessionStorage === 'undefined') return;
	try {
		const raw = sessionStorage.getItem(DRAFTS_KEY);
		if (!raw) return;
		const parsed = JSON.parse(raw) as Record<string, unknown>;
		if (!parsed || typeof parsed !== 'object') return;
		for (const [id, graph] of Object.entries(parsed)) {
			if (typeof id === 'string' && isSnapshot(graph)) {
				snapshots.set(id, graph);
			}
		}
	} catch {
		sessionStorage.removeItem(DRAFTS_KEY);
	}
}

function writeDraftsToSession(): void {
	if (typeof sessionStorage === 'undefined') return;
	try {
		const obj: Record<string, FlowGraphSnapshot> = {};
		for (const [id, graph] of snapshots) {
			obj[id] = graph;
		}
		sessionStorage.setItem(DRAFTS_KEY, JSON.stringify(obj));
	} catch {
		/* quota */
	}
}

function removeDraftFromSession(id: string): void {
	snapshots.delete(id);
	writeDraftsToSession();
}

/** Précharge le chunk Rete pour ouvrir l’éditeur plus vite. */
export function warmFlowEditor(): Promise<unknown> {
	if (!editorWarm) {
		editorWarm = import('#lib/editor/rete.js');
	}
	return editorWarm;
}

export function cacheFlow(flow: Flow): void {
	flowCache.set(flow.id, flow);
	if (!snapshots.has(flow.id)) {
		snapshots.set(flow.id, graphSnapshot(flow.graph));
		writeDraftsToSession();
	}
}

export function peekCachedFlow(id: string): Flow | null {
	return flowCache.get(id) ?? null;
}

function readMeta(): OpenFlowTab[] {
	if (typeof sessionStorage === 'undefined') return [];
	try {
		const raw = sessionStorage.getItem(META_KEY);
		if (!raw) return [];
		const parsed = JSON.parse(raw) as { id: string; name: string; dirty?: boolean }[];
		if (!Array.isArray(parsed)) return [];
		return parsed
			.filter((t) => t && typeof t.id === 'string' && typeof t.name === 'string')
			.map((t) => ({
				id: t.id,
				name: t.name,
				dirty: !!t.dirty
			}));
	} catch {
		sessionStorage.removeItem(META_KEY);
		return [];
	}
}

function writeMeta(tabs: OpenFlowTab[]) {
	if (typeof sessionStorage === 'undefined') return;
	try {
		sessionStorage.setItem(
			META_KEY,
			JSON.stringify(tabs.map(({ id, name, dirty }) => ({ id, name, dirty })))
		);
	} catch {
		/* quota */
	}
}

if (typeof sessionStorage !== 'undefined') {
	readDraftsFromSession();
}

function createOpenFlowsStore() {
	const { subscribe, update, set } = writable<OpenFlowsState>({
		tabs: typeof sessionStorage !== 'undefined' ? readMeta() : [],
		activeId: null
	});

	return {
		subscribe,
		open(flow: { id: string; name: string }) {
			update((s) => {
				const exists = s.tabs.some((t) => t.id === flow.id);
				const tabs = exists
					? s.tabs.map((t) => (t.id === flow.id ? { ...t, name: flow.name } : t))
					: [...s.tabs, { id: flow.id, name: flow.name, dirty: false }];
				writeMeta(tabs);
				return { tabs, activeId: flow.id };
			});
		},
		activate(id: string) {
			update((s) => ({ ...s, activeId: id }));
		},
		close(id: string) {
			removeDraftFromSession(id);
			flowCache.delete(id);
			let nextActive: string | null = null;
			update((s) => {
				const idx = s.tabs.findIndex((t) => t.id === id);
				const tabs = s.tabs.filter((t) => t.id !== id);
				writeMeta(tabs);
				if (s.activeId === id) {
					nextActive = tabs[Math.max(0, idx - 1)]?.id ?? tabs[0]?.id ?? null;
				} else {
					nextActive = s.activeId;
				}
				return { tabs, activeId: nextActive };
			});
			return nextActive;
		},
		setDirty(id: string, dirty: boolean) {
			update((s) => {
				const tabs = s.tabs.map((t) => (t.id === id ? { ...t, dirty } : t));
				writeMeta(tabs);
				return { ...s, tabs };
			});
		},
		rename(id: string, name: string) {
			update((s) => {
				const tabs = s.tabs.map((t) => (t.id === id ? { ...t, name } : t));
				writeMeta(tabs);
				return { ...s, tabs };
			});
		},
		/** Conserve le graphe courant (mémoire + session) pour bascule / F5. */
		stashDraft(id: string, graph: FlowGraphSnapshot) {
			snapshots.set(id, graph);
			writeDraftsToSession();
		},
		peekDraft(id: string): FlowGraphSnapshot | null {
			return snapshots.get(id) ?? null;
		},
		takeDraft(id: string): FlowGraphSnapshot | null {
			const g = snapshots.get(id) ?? null;
			if (g) removeDraftFromSession(id);
			return g;
		},
		clearDraft(id: string) {
			removeDraftFromSession(id);
		},
		reset() {
			snapshots.clear();
			flowCache.clear();
			writeMeta([]);
			if (typeof sessionStorage !== 'undefined') {
				try {
					sessionStorage.removeItem(DRAFTS_KEY);
				} catch {
					/* ignore */
				}
			}
			set({ tabs: [], activeId: null });
		}
	};
}

export const openFlows = createOpenFlowsStore();

export function getOpenFlows(): OpenFlowsState {
	return get(openFlows);
}

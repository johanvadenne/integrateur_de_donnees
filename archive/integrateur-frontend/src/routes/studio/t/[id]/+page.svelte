<script lang="ts">
	/**
	 * Éditeur de pipeline (Studio, refonte UX phase 1) :
	 * bibliothèque | canvas plein écran | inspecteur — drawer console en bas.
	 * Brouillon autosauvegardé en local, « Publier » crée la version immuable.
	 */
	import { onDestroy } from 'svelte';
	import { beforeNavigate } from '$app/navigation';
	import { page } from '$app/state';

	import { api } from '$lib/api/client';
	import type {
		Execution,
		LogsResponse,
		Page,
		Project,
		Template,
		TemplateVersion
	} from '$lib/api/types';
	import ApiPublishModal from '$lib/components/ApiPublishModal.svelte';
	import NodeInspector from '$lib/components/NodeInspector.svelte';
	import NodeLibrary from '$lib/components/NodeLibrary.svelte';
	import NodeProperties from '$lib/components/NodeProperties.svelte';
	import ShareModal from '$lib/components/ShareModal.svelte';
	import TriggersPanel from '$lib/components/TriggersPanel.svelte';
	import {
		createPipelineEditor,
		type PipelineEditor,
		type PipelineNode,
		type TemplateGraph
	} from '$lib/editor/rete';
	import { icon as svgIcon } from '$lib/icons';
	import { t } from '$lib/i18n';
	import { statusLabel } from '$lib/labels';
	import { validateGraph, type Issue } from '$lib/editor/validate';
	import { getAccessToken } from '$lib/stores/auth';
	import { clearDraft, loadDraft, saveDraft } from '$lib/stores/draft';
	import {
		getCopiedNodes,
		parseClipboard,
		serializeForClipboard,
		setCopiedNodes,
		type CopiedNode
	} from '$lib/stores/nodeClipboard';
	import { getBaseUrl } from '$lib/stores/instance';
	import { openTab } from '$lib/stores/tabs';
	import { toast } from '$lib/stores/toast';

	const EXAMPLE: TemplateGraph = {
		nodes: [
			{
				id: 'source',
				type: 'input/inline',
				position: { x: 60, y: 120 },
				config: {
					rows: [
						{ nom: 'Ada', age: 36 },
						{ nom: 'Tim', age: 12 }
					]
				}
			},
			{
				id: 'majeurs',
				type: 'transform/filter',
				position: { x: 340, y: 120 },
				config: { condition: 'row.age >= 18' }
			}
		],
		edges: [{ source: 'source', target: 'majeurs' }]
	};

	let template = $state<Template | null>(null);
	let view = $state<'visual' | 'json'>('visual');
	let jsonContent = $state('');
	let commitMessage = $state('');
	let dirty = $state(false);
	// Hash SHA-256 du contenu déjà enregistré (retour test 04) : « Enregistrer »
	// ne crée une nouvelle version que si le contenu a réellement changé.
	let savedHash = $state<string | null>(null);
	let error = $state<string | null>(null);
	let draftBanner = $state(false);

	let executions = $state<Execution[]>([]);
	let logs = $state<LogsResponse | null>(null);
	let watching = $state<string | null>(null);
	let pollTimer: ReturnType<typeof setInterval> | null = null;
	let draftTimer: ReturnType<typeof setTimeout> | null = null;

	let drawerOpen = $state(false);
	let drawerTab = $state<'config' | 'console' | 'history' | 'data' | 'issues'>('console');
	/** Problèmes de configuration détectés avant exécution (audit UX). */
	let issues = $state<Issue[]>([]);
	/** Nom du nœud figé à la validation (lire editorApi dans le markup le rendrait faussement réactif). */
	let issueLabels = $state<Record<string, string>>({});
	const blockingIssues = $derived(issues.filter((i) => i.severity === 'error'));
	let shareOpen = $state(false);
	let apiOpen = $state(false);
	let published = $state(false);
	// Panneau droit rabattable (retour test 05) — la gouttière reste visible.
	let inspectorCollapsed = $state(false);
	// Bibliothèque repliable (ux-analyse-2).
	let libraryCollapsed = $state(false);
	let projectName = $state<string | null>(null);

	// Tiroir bas redimensionnable à la souris (retour test 05) : hauteur en px,
	// mémorisée par navigateur, bornée pour que canvas et barre restent visibles.
	const DRAWER_MIN = 96;
	let drawerHeight = $state(224);
	let drawerResizing = $state(false);

	function drawerMax(): number {
		return typeof window === 'undefined' ? 600 : Math.max(DRAWER_MIN, window.innerHeight - 220);
	}

	function startDrawerResize(event: PointerEvent) {
		event.preventDefault();
		drawerResizing = true;
		const startY = event.clientY;
		const startHeight = drawerHeight;
		const move = (e: PointerEvent) => {
			// Le tiroir grandit vers le haut : déplacer la poignée vers le haut
			// (clientY décroissant) augmente la hauteur.
			drawerHeight = Math.min(
				drawerMax(),
				Math.max(DRAWER_MIN, startHeight + (startY - e.clientY))
			);
		};
		const up = () => {
			drawerResizing = false;
			window.removeEventListener('pointermove', move);
			window.removeEventListener('pointerup', up);
			try {
				localStorage.setItem('studio_drawer_h', String(Math.round(drawerHeight)));
			} catch {
				/* stockage indisponible : hauteur non mémorisée */
			}
		};
		window.addEventListener('pointermove', move);
		window.addEventListener('pointerup', up);
	}

	// Aperçu des données par nœud (T-094), rempli par les événements data_preview
	type Preview = { columns: string[]; rows: unknown[] };
	let previews = $state<Record<string, Preview>>({});

	// Exécution de nœud : jeux de données mémorisés par « Jusqu'ici »
	// (capture `<id>::input` du moteur), persistés par template.
	type PinnedInput = { rows: unknown[]; at: string };
	let pinnedInputs = $state<Record<string, PinnedInput>>({});

	function loadPins(id: string): Record<string, PinnedInput> {
		try {
			return JSON.parse(localStorage.getItem(`pin:${id}`) ?? '{}');
		} catch {
			return {};
		}
	}
	function savePins() {
		if (!loadedId) return;
		try {
			localStorage.setItem(`pin:${loadedId}`, JSON.stringify(pinnedInputs));
		} catch {
			/* quota localStorage : la mémorisation reste en session */
		}
	}

	// Console riche : filtres par gravité et par nœud
	let logLevelFilter = $state<'all' | 'errors'>('all');
	let logNodeFilter = $state('');

	function isErrorLine(line: LogsResponse['lines'][number]): boolean {
		if (line.type === 'node_failed' || line.type === 'pipeline_failed') return true;
		// LogLevel proto : 1 = error, 2 = warn
		return (
			line.type === 'log' && typeof line.level === 'number' && line.level >= 1 && line.level <= 2
		);
	}

	const visibleLines = $derived(
		(logs?.lines ?? []).filter((line) => {
			if (line.type === 'data_preview' || line.type === 'checkpoint') return false;
			if (logLevelFilter === 'errors' && !isErrorLine(line)) return false;
			if (logNodeFilter && line.node_id !== logNodeFilter) return false;
			return true;
		})
	);
	const logNodeIds = $derived([
		...new Set(
			(logs?.lines ?? [])
				// data_preview exclus : la capture `<id>::input` n'est pas un nœud
				.filter((line) => line.type !== 'data_preview' && line.type !== 'checkpoint')
				.map((line) => (typeof line.node_id === 'string' ? line.node_id : ''))
				.filter(Boolean)
		)
	]);

	function lineColor(line: LogsResponse['lines'][number]): string {
		if (line.type === 'node_failed' || line.type === 'pipeline_failed') return 'text-red-400';
		if (isErrorLine(line)) return 'text-amber-300';
		if (line.type === 'node_completed' || line.type === 'pipeline_completed')
			return 'text-emerald-300';
		return 'text-zinc-300';
	}

	/** Clic sur une ligne de console → sélectionne le nœud sur le canvas. */
	function focusNode(nodeId: string) {
		const node = editorApi?.getNode(nodeId);
		if (!node) return;
		selectedNode = node;
		editorApi?.selectNode(nodeId);
	}

	function previewColumns(preview: Preview): string[] {
		if (preview.columns.length > 0) return preview.columns;
		const columns: string[] = [];
		for (const row of preview.rows) {
			if (row && typeof row === 'object' && !Array.isArray(row)) {
				for (const key of Object.keys(row)) {
					if (!columns.includes(key)) columns.push(key);
				}
			}
		}
		return columns;
	}

	function previewCell(row: unknown, column: string | null): string {
		const value = column === null ? row : (row as Record<string, unknown>)?.[column];
		if (value === undefined || value === null) return '';
		const text = typeof value === 'object' ? JSON.stringify(value) : String(value);
		return text.length > 200 ? `${text.slice(0, 200)}…` : text;
	}

	let canvasElement = $state<HTMLDivElement | null>(null);
	let editorApi: PipelineEditor | null = null;
	let selectedNode = $state<PipelineNode | null>(null);
	let extras: Record<string, unknown> = {};
	// Variables d'entrée du template (retour test 04) — réactif pour l'onglet
	// Variables ; réinjecté dans le graphe sérialisé.
	type VarDef = { type?: string; default?: unknown };
	let templateVars = $state<Record<string, VarDef>>({});
	let loadedId: string | null = null;

	function syncTemplateVars(graph: TemplateGraph) {
		const vars = (graph as { variables?: Record<string, VarDef> }).variables;
		templateVars = vars && typeof vars === 'object' ? { ...vars } : {};
	}

	const templateId = $derived(page.params.id);

	// La configuration d'un nœud vit dans le tiroir du bas (retour test 04) :
	// sélectionner un nœud l'y affiche directement, avec toute la largeur.
	$effect(() => {
		if (selectedNode) {
			drawerTab = 'config';
			drawerOpen = true;
		}
	});

	// (Re)charge quand l'onglet actif change — le canvas est réutilisé
	$effect(() => {
		const element = canvasElement;
		const id = templateId;
		if (!element || !id) return;
		if (!editorApi) {
			createPipelineEditor(
				element,
				(nodeId) => {
					selectedNode = nodeId ? (editorApi?.getNode(nodeId) ?? null) : null;
				},
				() => markDirty(),
				// Câblage refusé (retour test 06) : lecture = source, écriture = puits
				(reason) => toast('info', $t(`canvas.reject_${reason}`))
			).then(async (api) => {
				editorApi = api;
				await loadTemplate(id);
			});
		} else if (loadedId !== id) {
			loadTemplate(id);
		}
	});

	// Hauteur du tiroir mémorisée (retour test 05).
	$effect(() => {
		try {
			const saved = Number(localStorage.getItem('studio_drawer_h'));
			if (saved >= DRAWER_MIN) drawerHeight = Math.min(drawerMax(), saved);
		} catch {
			/* stockage indisponible : hauteur par défaut */
		}
	});

	onDestroy(() => {
		stopPolling();
		stopDebug();
		if (draftTimer) clearTimeout(draftTimer);
		if (historyTimer) clearTimeout(historyTimer);
		editorApi?.destroy();
	});

	// Sauvegarde silencieuse du brouillon avant de quitter (retour test 03 :
	// plus aucun message de brouillon — le travail est simplement conservé en
	// local et restauré au retour, sans dialogue ni bannière ni badge).
	beforeNavigate(() => {
		if (!dirty) return;
		if (draftTimer) clearTimeout(draftTimer);
		const graph = currentGraph(true);
		if (loadedId && graph && template) saveDraft(loadedId, graph, template.current_version);
	});

	/** Revalide le graphe et pose les pastilles sur les nœuds concernés. */
	function revalidate() {
		const graph = currentGraph(true);
		if (!graph) return;
		issues = validateGraph(graph);
		issueLabels = Object.fromEntries(
			issues.map((issue) => [issue.nodeId, editorApi?.getNode(issue.nodeId)?.label ?? issue.nodeId])
		);
		const levels: Record<string, 'error' | 'warning'> = {};
		for (const issue of issues) {
			if (levels[issue.nodeId] !== 'error') levels[issue.nodeId] = issue.severity;
		}
		editorApi?.setIssues(levels);
	}

	function markDirty() {
		dirty = true;
		revalidate();
		pushHistory();
		// Brouillon autosauvegardé (débouncé)
		if (draftTimer) clearTimeout(draftTimer);
		draftTimer = setTimeout(() => {
			const id = loadedId;
			const graph = currentGraph(true);
			if (id && graph && template) {
				saveDraft(id, graph, template.current_version);
			}
		}, 800);
	}

	// --- Undo/redo : pile d'instantanés du graphe (poussés débouncés) ---
	let history: string[] = [];
	let historyIndex = -1;
	let historyTimer: ReturnType<typeof setTimeout> | null = null;
	let canUndo = $state(false);
	let canRedo = $state(false);

	function syncHistoryFlags() {
		canUndo = historyIndex > 0;
		canRedo = historyIndex < history.length - 1;
	}

	function pushHistory(immediate = false) {
		if (historyTimer) clearTimeout(historyTimer);
		historyTimer = null;
		const push = () => {
			const graph = currentGraph(true);
			if (!graph) return;
			const snapshot = JSON.stringify(graph);
			if (snapshot === history[historyIndex]) return;
			history = [...history.slice(0, historyIndex + 1), snapshot].slice(-50);
			historyIndex = history.length - 1;
			syncHistoryFlags();
		};
		if (immediate) push();
		else historyTimer = setTimeout(push, 500);
	}

	async function applySnapshot(snapshot: string) {
		const graph = JSON.parse(snapshot) as TemplateGraph;
		const { nodes: _n, edges: _e, ...rest } = graph;
		extras = rest;
		syncTemplateVars(graph);
		selectedNode = null;
		if (view === 'json') jsonContent = JSON.stringify(graph, null, 2);
		else await editorApi?.load(graph, { fit: false });
		dirty = true;
		if (loadedId && template) saveDraft(loadedId, graph, template.current_version);
	}

	async function undoEdit() {
		if (historyTimer) pushHistory(true); // modifs en attente → un cran d'abord
		if (historyIndex <= 0) return;
		historyIndex -= 1;
		syncHistoryFlags();
		await applySnapshot(history[historyIndex]);
	}

	async function redoEdit() {
		if (historyIndex >= history.length - 1) return;
		historyIndex += 1;
		syncHistoryFlags();
		await applySnapshot(history[historyIndex]);
	}

	async function loadTemplate(id: string) {
		// Un autosave en attente sauverait l'ancien canvas sous le nouvel id
		if (draftTimer) clearTimeout(draftTimer);
		loadedId = id;
		selectedNode = null;
		stopPolling();
		stopDebug();
		breakpoints = new Set();
		watching = null;
		logs = null;
		previews = {};
		pinnedInputs = loadPins(id);
		error = null;
		draftBanner = false;

		// Le détail renvoie { template, latest_version } — la dernière version
		// est incluse, pas besoin d'un second appel.
		const detail = await api.get<{ template: Template; latest_version: TemplateVersion | null }>(
			`/api/templates/${id}`
		);
		template = detail.template;
		published = detail.template.published ?? false;
		projectName = null;
		openTab({ id, name: template.name });
		// Nom du projet dans l'en-tête (ux-analyse-2) — non bloquant si l'appel échoue.
		api.get<Project>(`/api/projects/${template.project_id}`).then(
			(project) => {
				if (loadedId === id) projectName = project.name;
			},
			() => {
				/* projet inaccessible : on garde le titre pipeline seul */
			}
		);

		let graph: TemplateGraph = EXAMPLE;
		if (detail.latest_version) {
			graph = detail.latest_version.content as TemplateGraph;
		}
		// Référence de comparaison = contenu publié (null si aucune version).
		savedHash = detail.latest_version
			? await graphHash(detail.latest_version.content as TemplateGraph)
			: null;

		// Brouillon local plus récent que la version publiée ?
		const draft = loadDraft(id);
		if (draft && draft.baseVersion === template.current_version) {
			graph = draft.graph as TemplateGraph;
			draftBanner = true;
		}

		const { nodes: _n, edges: _e, ...rest } = graph;
		extras = rest;
		syncTemplateVars(graph);
		await editorApi?.load(graph);
		jsonContent = JSON.stringify(graph, null, 2);
		dirty = draftBanner; // un brouillon restauré = travail non publié
		history = [];
		historyIndex = -1;
		pushHistory(true); // instantané de départ (cible du premier Ctrl+Z)
		revalidate();
		await refreshExecutions();
	}

	async function refreshExecutions() {
		if (!loadedId) return;
		const result = await api.get<Page<Execution>>(
			`/api/templates/${loadedId}/executions?per_page=10`
		);
		executions = result.items;
	}

	function currentGraph(silent = false): TemplateGraph | null {
		if (view === 'json') {
			try {
				return JSON.parse(jsonContent) as TemplateGraph;
			} catch (e) {
				if (!silent) error = `JSON invalide : ${e instanceof Error ? e.message : e}`;
				return null;
			}
		}
		if (!editorApi) return null;
		// Les variables d'entrée du template (onglet Variables) sont réactives
		// à part ; on les réinjecte dans le graphe sérialisé.
		const variables = Object.keys(templateVars).length > 0 ? { variables: templateVars } : {};
		return { ...extras, ...variables, ...editorApi.serialize() };
	}

	/** Sérialisation canonique (clés triées) → hash stable indépendant de l'ordre. */
	function stableStringify(value: unknown): string {
		if (Array.isArray(value)) return `[${value.map(stableStringify).join(',')}]`;
		if (value && typeof value === 'object') {
			return `{${Object.keys(value as object)
				.sort()
				.map(
					(k) => `${JSON.stringify(k)}:${stableStringify((value as Record<string, unknown>)[k])}`
				)
				.join(',')}}`;
		}
		return JSON.stringify(value) ?? 'null';
	}

	async function graphHash(graph: TemplateGraph): Promise<string> {
		const data = new TextEncoder().encode(stableStringify(graph));
		const buffer = await crypto.subtle.digest('SHA-256', data);
		return [...new Uint8Array(buffer)].map((b) => b.toString(16).padStart(2, '0')).join('');
	}

	async function switchView(target: 'visual' | 'json') {
		if (target === view) return;
		error = null;
		if (target === 'json') {
			const graph = currentGraph();
			if (graph) jsonContent = JSON.stringify(graph, null, 2);
			view = 'json';
		} else {
			const graph = currentGraph();
			if (!graph) return;
			const { nodes: _n, edges: _e, ...rest } = graph;
			extras = rest;
			syncTemplateVars(graph);
			await editorApi?.load(graph, { fit: false });
			view = 'visual';
		}
	}

	/** Copie le JSON courant du template dans le presse-papiers (retour test). */
	async function copyJson() {
		const graph = currentGraph();
		if (!graph) return;
		try {
			await navigator.clipboard.writeText(JSON.stringify(graph, null, 2));
			toast('success', $t('editor.copied'));
		} catch {
			toast('error', 'Presse-papiers indisponible');
		}
	}

	/** Télécharge le JSON courant du template (retour test). */
	function downloadJson() {
		const graph = currentGraph();
		if (!graph) return;
		const blob = new Blob([JSON.stringify(graph, null, 2)], { type: 'application/json' });
		const url = URL.createObjectURL(blob);
		const link = document.createElement('a');
		link.href = url;
		link.download = `${template?.name ?? 'template'}.json`;
		link.click();
		URL.revokeObjectURL(url);
	}

	/**
	 * Enregistrer = créer la version immuable du template complet — mais
	 * seulement si le contenu a changé (comparaison par hash, retour test 04).
	 * Le brouillon local est purgé.
	 */
	async function publish() {
		error = null;
		const graph = currentGraph();
		if (!graph || !loadedId) return;
		// Rien à enregistrer si identique à la dernière version (hash égal).
		const hash = await graphHash(graph);
		if (hash === savedHash) {
			dirty = false;
			toast('info', $t('editor.no_changes'));
			return;
		}
		try {
			await api.post(`/api/templates/${loadedId}/versions`, {
				content: graph,
				commit_message: commitMessage.trim() || undefined
			});
			commitMessage = '';
			dirty = false;
			draftBanner = false;
			savedHash = hash;
			if (draftTimer) clearTimeout(draftTimer); // sinon l'autosave recrée un brouillon
			clearDraft(loadedId);
			template = (await api.get<{ template: Template }>(`/api/templates/${loadedId}`)).template;
			toast('success', $t('editor.published'));
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	async function run() {
		error = null;
		revalidate();
		if (blockingIssues.length > 0) {
			drawerTab = 'issues';
			drawerOpen = true;
			const first = blockingIssues[0];
			const summary = `${issueLabels[first.nodeId] ?? first.nodeId} — ${first.message}`;
			if (
				!confirm(
					`${blockingIssues.length} ${$t('issues.blocking')}

${summary}

${$t('issues.run_anyway')}`
				)
			) {
				return;
			}
		}
		if (dirty || template?.current_version === 0) await publish();
		if (error || !loadedId) return;
		try {
			const result = await api.post<{ execution_id: string }>(
				`/api/templates/${loadedId}/execute`,
				{}
			);
			drawerOpen = true;
			drawerTab = 'console';
			watch(result.execution_id);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	/**
	 * Exécution d'un seul nœud (3 modes) :
	 * - upto   : prédécesseurs + nœud (le moteur mémorise l'entrée reçue) ;
	 * - pinned : nœud seul, avec les données mémorisées par « upto » ;
	 * - custom : nœud seul, avec un jeu de données écrit à la main.
	 */
	async function runNode(
		nodeId: string,
		opts: { mode: 'upto' | 'pinned' | 'custom'; rows?: unknown[] }
	) {
		error = null;
		if (dirty || template?.current_version === 0) await publish();
		if (error || !loadedId) return;
		const body: Record<string, unknown> = { target_node_id: nodeId };
		if (opts.mode === 'pinned') {
			const pinned = pinnedInputs[nodeId];
			if (!pinned) {
				error = $t('run_node.no_pinned');
				return;
			}
			body.target_input = pinned.rows;
		} else if (opts.mode === 'custom') {
			body.target_input = opts.rows ?? [];
		}
		try {
			const result = await api.post<{ execution_id: string }>(
				`/api/templates/${loadedId}/execute`,
				body
			);
			drawerOpen = true;
			drawerTab = 'console';
			watch(result.execution_id);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	/**
	 * Test du flux jusqu'à un nœud (onglet Test) : dry-run (écritures simulées
	 * si non autorisées) et verbosité élevée pour un maximum de logs. Avec un
	 * jeu de test, seul le nœud s'exécute sur ces lignes.
	 */
	async function testNode(
		nodeId: string,
		opts: { rows?: unknown[]; dryRun: boolean; verbosity: number }
	) {
		error = null;
		if (dirty || template?.current_version === 0) await publish();
		if (error || !loadedId) return;
		const body: Record<string, unknown> = {
			target_node_id: nodeId,
			dry_run: opts.dryRun,
			verbosity: opts.verbosity
		};
		if (opts.rows) body.target_input = opts.rows;
		try {
			const result = await api.post<{ execution_id: string }>(
				`/api/templates/${loadedId}/execute`,
				body
			);
			drawerOpen = true;
			drawerTab = 'console';
			watch(result.execution_id);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	function watch(executionId: string) {
		watching = executionId;
		logs = null;
		previews = {};
		drawerOpen = true;
		editorApi?.clearStatuses();
		stopPolling();
		pollTimer = setInterval(async () => {
			try {
				const [execution, logResult] = await Promise.all([
					api.get<Execution>(`/api/executions/${executionId}`),
					api.get<LogsResponse>(`/api/executions/${executionId}/logs?limit=500`)
				]);
				logs = logResult;
				for (const line of logResult.lines) {
					const nodeId = typeof line.node_id === 'string' ? line.node_id : null;
					if (!nodeId) continue;
					if (line.type === 'data_preview' && nodeId.endsWith('::input')) {
						// Capture de l'entrée du nœud cible (« Jusqu'ici ») → mémorisée
						const base = nodeId.slice(0, -'::input'.length);
						pinnedInputs[base] = {
							rows: Array.isArray(line.rows) ? (line.rows as unknown[]) : [],
							at: new Date().toISOString()
						};
						savePins();
						continue;
					}
					if (line.type === 'data_preview') {
						previews[nodeId] = {
							columns: Array.isArray(line.columns) ? (line.columns as string[]) : [],
							rows: Array.isArray(line.rows) ? (line.rows as unknown[]) : []
						};
					}
					if (line.type === 'node_started') editorApi?.setNodeStatus(nodeId, 'running');
					if (line.type === 'node_completed') {
						editorApi?.setNodeStatus(nodeId, 'success', {
							rows: typeof line.rows_out === 'number' ? line.rows_out : undefined,
							ms: typeof line.duration_ms === 'number' ? line.duration_ms : undefined
						});
					}
					if (line.type === 'node_failed') {
						editorApi?.setNodeStatus(nodeId, 'failed', {
							error: typeof line.error === 'string' ? line.error : undefined
						});
					}
				}
				await refreshExecutions();
				if (!['queued', 'running'].includes(execution.status)) {
					stopPolling();
					toast(
						execution.status === 'success' ? 'success' : 'error',
						execution.status === 'success' ? $t('editor.run_success') : $t('editor.run_failed')
					);
				}
			} catch {
				stopPolling();
			}
		}, 1000);
	}

	function stopPolling() {
		if (pollTimer) clearInterval(pollTimer);
		pollTimer = null;
	}

	async function resumeExecution(executionId: string) {
		error = null;
		try {
			await api.post(`/api/executions/${executionId}/resume`, {});
			watch(executionId);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	// --- Debug pas-à-pas (T-095/096) : session WebSocket vers le moteur ---
	let debugging = $state(false);
	let debugPaused = $state(false);
	let debugNode = $state<string | null>(null);
	let breakpoints = $state<Set<string>>(new Set());
	let debugWs: WebSocket | null = null;

	function toggleBreakpoint(id: string) {
		const next = new Set(breakpoints);
		if (next.has(id)) next.delete(id);
		else next.add(id);
		breakpoints = next;
		editorApi?.setBreakpoint(id, next.has(id));
	}

	function wsUrl(path: string): string {
		const base = getBaseUrl();
		if (base) return base.replace(/^http/, 'ws') + path;
		const proto = location.protocol === 'https:' ? 'wss' : 'ws';
		return `${proto}://${location.host}${path}`;
	}

	async function startDebug() {
		error = null;
		if (dirty || template?.current_version === 0) await publish();
		if (error || !loadedId) return;
		stopDebug();
		stopPolling();
		editorApi?.clearStatuses();
		logs = { lines: [], offset: 0, count: 0, total: 0 };
		previews = {};
		drawerOpen = true;
		drawerTab = 'console';

		const token = getAccessToken() ?? '';
		const ws = new WebSocket(
			wsUrl(`/api/templates/${loadedId}/debug?access_token=${encodeURIComponent(token)}`)
		);
		debugWs = ws;
		ws.onopen = () => {
			debugging = true;
			ws.send(JSON.stringify({ breakpoints: [...breakpoints], watch: [] }));
		};
		ws.onmessage = (event) => onDebugMessage(event.data as string);
		ws.onclose = () => {
			debugging = false;
			debugPaused = false;
			debugNode = null;
			debugWs = null;
		};
		ws.onerror = () => {
			error = 'Session de debug interrompue.';
		};
	}

	function onDebugMessage(data: string) {
		let msg: Record<string, unknown>;
		try {
			msg = JSON.parse(data);
		} catch {
			return;
		}
		if (msg.type === 'breakpoint') {
			debugPaused = true;
			debugNode = typeof msg.node_id === 'string' ? msg.node_id : null;
			if (debugNode) {
				editorApi?.setNodeStatus(debugNode, 'paused');
				selectDebugNode(debugNode);
			}
			return;
		}
		if (msg.type === 'data') {
			const nodeId = typeof msg.node_id === 'string' ? msg.node_id : null;
			const output = (msg.output ?? {}) as Record<string, unknown>;
			const port = Array.isArray(output.output)
				? output.output
				: ((Object.values(output).find(Array.isArray) as unknown[] | undefined) ?? []);
			if (nodeId) previews[nodeId] = { columns: [], rows: port };
			return;
		}
		if (msg.type === 'error') {
			error = typeof msg.message === 'string' ? msg.message : 'erreur debug';
			return;
		}
		appendDebugLine(msg as LogsResponse['lines'][number]);
	}

	function selectDebugNode(nodeId: string) {
		const node = editorApi?.getNode(nodeId);
		if (node) {
			selectedNode = node;
			editorApi?.selectNode(nodeId);
		}
	}

	function appendDebugLine(line: LogsResponse['lines'][number]) {
		if (logs) logs = { ...logs, lines: [...logs.lines, line], count: logs.count + 1 };
		const nodeId = typeof line.node_id === 'string' ? line.node_id : null;
		if (nodeId) {
			if (line.type === 'node_started') {
				editorApi?.setNodeStatus(nodeId, 'running');
				debugPaused = false;
			}
			if (line.type === 'node_completed') {
				editorApi?.setNodeStatus(nodeId, 'success', {
					rows: typeof line.rows_out === 'number' ? line.rows_out : undefined,
					ms: typeof line.duration_ms === 'number' ? line.duration_ms : undefined
				});
			}
			if (line.type === 'node_failed') {
				editorApi?.setNodeStatus(nodeId, 'failed', {
					error: typeof line.error === 'string' ? line.error : undefined
				});
			}
		}
		if (line.type === 'pipeline_completed') {
			toast('success', $t('debug.finished'));
			stopDebug();
			refreshExecutions();
		}
		if (line.type === 'pipeline_failed') {
			toast('error', $t('editor.run_failed'));
			stopDebug();
		}
	}

	function stepDebug() {
		debugPaused = false;
		debugWs?.send(JSON.stringify({ cmd: 'step' }));
	}
	function continueDebug() {
		debugPaused = false;
		debugWs?.send(JSON.stringify({ cmd: 'continue' }));
	}
	function stopDebug() {
		if (debugWs) {
			try {
				debugWs.send(JSON.stringify({ cmd: 'stop' }));
			} catch {
				/* socket déjà fermé */
			}
			debugWs.close();
			debugWs = null;
		}
		debugging = false;
		debugPaused = false;
		debugNode = null;
	}

	async function addNode(type: string, at?: { x: number; y: number }) {
		if (!editorApi) return;
		const id = await editorApi.addNode(type, at);
		selectedNode = editorApi.getNode(id) ?? null;
		markDirty();
	}

	/** Dépôt d'un nœud glissé depuis la bibliothèque. */
	function onDrop(event: DragEvent) {
		event.preventDefault();
		const type = event.dataTransfer?.getData('application/x-node-type');
		if (!type) return;
		addNode(type, { x: event.clientX, y: event.clientY });
	}

	/** Supprime la sélection : tous les nœuds Ctrl+sélectionnés (retour test). */
	async function removeSelected() {
		if (!editorApi) return;
		const ids = new Set(editorApi.getSelectedIds());
		if (selectedNode) ids.add(selectedNode.id);
		if (ids.size === 0) return;
		for (const id of ids) await editorApi.removeNode(id);
		selectedNode = null;
		markDirty();
	}

	/** Nœud Connexion : bascule vers un autre service (retour test). */
	async function changeNodeType(id: string, type: string) {
		if (!editorApi) return;
		await editorApi.changeNodeType(id, type);
		markDirty();
		// Le nœud garde la même référence : re-sélection forcée pour que
		// l'inspecteur recalcule sa définition (champs du nouveau service).
		selectedNode = null;
		queueMicrotask(() => (selectedNode = editorApi?.getNode(id) ?? null));
	}

	/** Ajoute un nœud avec une config donnée (collage). Renvoie son id. */
	async function addNodeWithConfig(spec: CopiedNode): Promise<string | undefined> {
		if (!editorApi) return;
		const id = await editorApi.addNode(spec.type);
		const created = editorApi.getNode(id);
		if (created) {
			created.config = structuredClone(spec.config ?? {});
			if (spec.error_handling) {
				created.errorHandling = spec.error_handling as typeof created.errorHandling;
			}
			editorApi.refreshNode(id);
		}
		return id;
	}

	/** Copie le(s) nœud(s) sélectionné(s) — mémoire + presse-papiers système. */
	function copyNodes() {
		if (!editorApi) return;
		const ids = new Set(editorApi.getSelectedIds());
		if (selectedNode) ids.add(selectedNode.id);
		const specs: CopiedNode[] = [];
		for (const id of ids) {
			const node = editorApi.getNode(id);
			if (node) {
				specs.push({
					type: node.nodeType,
					config: structuredClone(node.config ?? {}),
					error_handling: node.errorHandling
				});
			}
		}
		if (specs.length === 0) return;
		setCopiedNodes(specs);
		navigator.clipboard?.writeText(serializeForClipboard(specs)).catch(() => {});
		toast('success', specs.length === 1 ? $t('editor.node_copied') : $t('editor.nodes_copied'));
	}

	/** Colle les nœuds copiés (même template ou un autre) avec de nouveaux ids. */
	async function pasteNodes() {
		if (!editorApi) return;
		let specs: CopiedNode[] | null = null;
		try {
			const text = await navigator.clipboard?.readText();
			if (text) specs = parseClipboard(text);
		} catch {
			/* lecture presse-papiers bloquée → repli sur la mémoire */
		}
		if (!specs || specs.length === 0) specs = getCopiedNodes();
		if (specs.length === 0) return;
		let lastId: string | undefined;
		for (const spec of specs) lastId = await addNodeWithConfig(spec);
		if (lastId) selectedNode = editorApi.getNode(lastId) ?? null;
		markDirty();
		toast('success', specs.length === 1 ? $t('editor.node_pasted') : $t('editor.nodes_pasted'));
	}

	// Raccourcis clavier : Ctrl+S enregistrer, Ctrl+Enter exécuter, Suppr,
	// Ctrl+C / Ctrl+V copier-coller de nœuds.
	function onKeydown(event: KeyboardEvent) {
		const inField =
			event.target instanceof HTMLElement &&
			['INPUT', 'TEXTAREA', 'SELECT'].includes(event.target.tagName);
		if ((event.ctrlKey || event.metaKey) && event.key === 's') {
			event.preventDefault();
			publish();
		} else if ((event.ctrlKey || event.metaKey) && event.key === 'Enter') {
			event.preventDefault();
			run();
		} else if (event.key === 'Delete' && !inField) {
			// Supprime le nœud sélectionné OU toute la sélection au rectangle
			if (selectedNode || (editorApi?.getSelectedIds().length ?? 0) > 0) {
				event.preventDefault();
				removeSelected();
			}
		} else if ((event.ctrlKey || event.metaKey) && !inField && event.key.toLowerCase() === 'z') {
			event.preventDefault();
			if (event.shiftKey) redoEdit();
			else undoEdit();
		} else if ((event.ctrlKey || event.metaKey) && !inField && event.key.toLowerCase() === 'y') {
			event.preventDefault();
			redoEdit();
		} else if ((event.ctrlKey || event.metaKey) && !inField && event.key.toLowerCase() === 'c') {
			if (selectedNode || (editorApi?.getSelectedIds().length ?? 0) > 0) {
				event.preventDefault();
				copyNodes();
			}
		} else if ((event.ctrlKey || event.metaKey) && !inField && event.key.toLowerCase() === 'v') {
			event.preventDefault();
			pasteNodes();
		}
	}

	function statusColor(status: Execution['status']): string {
		return {
			success: 'text-green-600',
			error: 'text-red-600',
			cancelled: 'text-neutral-400',
			running: 'text-blue-600',
			queued: 'text-amber-600'
		}[status];
	}

	function logText(line: LogsResponse['lines'][number]): string {
		if (line.type === 'node_started') return `▶ ${line.node_id}`;
		if (line.type === 'node_completed')
			return `✓ ${line.node_id} (${line.duration_ms} ms, ${line.rows_out} lignes)`;
		if (line.type === 'node_failed') return `✗ ${line.node_id} : ${line.error}`;
		if (line.type === 'pipeline_completed')
			return `✓ pipeline terminé (${line.rows_processed} lignes, ${line.duration_ms} ms)`;
		if (line.type === 'pipeline_failed') return `✗ pipeline en échec : ${line.error}`;
		if (line.type === 'log') return `  [${line.node_id}] ${line.message}`;
		return JSON.stringify(line);
	}
</script>

<svelte:window onkeydown={onKeydown} />

<div class="flex h-full flex-col">
	<!-- Barre d'outils de l'éditeur -->
	<div class="flex items-center gap-3 border-b border-neutral-200 bg-white px-3 py-1.5">
		<h1 class="flex max-w-96 items-center gap-1.5 truncate text-sm font-semibold">
			{#if projectName}
				<span class="truncate font-normal text-neutral-400" title={projectName}>{projectName}</span>
				<span class="font-normal text-neutral-300">/</span>
			{/if}
			<span class="truncate">{template?.name ?? '…'}</span>
			<span class="font-normal text-neutral-400">
				v{template?.current_version ?? 0}{dirty ? ` · ${$t('editor.unsaved')}` : ''}
			</span>
			{#if published}
				<span
					class="shrink-0 rounded-full bg-emerald-100 px-1.5 text-xs font-medium text-emerald-700"
					title={$t('publish.badge')}
				>
					🌐 API
				</span>
			{/if}
		</h1>

		<div class="flex rounded-lg bg-neutral-100 p-0.5 text-xs">
			<button
				class="rounded-md px-2.5 py-0.5 {view === 'visual'
					? 'bg-white font-medium shadow-sm'
					: 'text-neutral-500'}"
				onclick={() => switchView('visual')}
			>
				{$t('editor.view_visual')}
			</button>
			<button
				class="rounded-md px-2.5 py-0.5 {view === 'json'
					? 'bg-white font-medium shadow-sm'
					: 'text-neutral-500'}"
				onclick={() => switchView('json')}
			>
				JSON
			</button>
		</div>

		{#if view === 'json'}
			<!-- Récupérer le JSON du template (retour test) -->
			<div class="flex gap-0.5">
				<button
					class="rounded-lg border border-neutral-200 px-2 py-0.5 text-xs text-neutral-500 transition hover:bg-neutral-100"
					onclick={copyJson}
				>
					⧉ {$t('editor.copy_json')}
				</button>
				<button
					class="rounded-lg border border-neutral-200 px-2 py-0.5 text-xs text-neutral-500 transition hover:bg-neutral-100"
					onclick={downloadJson}
				>
					⬇ {$t('editor.download_json')}
				</button>
			</div>
		{/if}

		<div class="flex-1"></div>

		{#if dirty}
			<input
				type="text"
				bind:value={commitMessage}
				placeholder={$t('editor.commit_placeholder')}
				class="w-48 rounded-lg border border-neutral-200 px-2.5 py-1 text-xs focus:border-neutral-400 focus:outline-none"
			/>
		{/if}
		<button
			class="tb-btn rounded-lg border border-neutral-300 px-3 py-1 text-xs font-medium transition hover:bg-neutral-100"
			title={$t('publish.title')}
			onclick={() => (apiOpen = true)}
		>
			<span class="tb-icon">{@html svgIcon('globe') ?? ''}</span> API
		</button>
		<button
			class="tb-btn rounded-lg border border-neutral-300 px-3 py-1 text-xs font-medium transition hover:bg-neutral-100"
			title={$t('editor.share')}
			onclick={() => (shareOpen = true)}
		>
			<span class="tb-icon">{@html svgIcon('share2') ?? ''}</span>
			{$t('editor.share')}
		</button>
		<button
			class="tb-btn rounded-lg border border-neutral-300 px-3 py-1 text-xs font-medium transition hover:bg-neutral-100"
			title="Ctrl+S — {$t('editor.save_hint')}"
			onclick={publish}
		>
			<span class="tb-icon">{@html svgIcon('save') ?? ''}</span>
			{$t('editor.save_template')}
		</button>
		<!-- Point d'arrêt du nœud sélectionné — juste avant Déboguer (retour test 05) -->
		{#if selectedNode}
			<button
				class="tb-btn rounded-lg border px-3 py-1 text-xs font-medium transition {breakpoints.has(
					selectedNode.id
				)
					? 'border-red-300 bg-red-50 text-red-700'
					: 'border-neutral-300 hover:bg-neutral-100'}"
				title={$t('debug.breakpoint')}
				onclick={() => selectedNode && toggleBreakpoint(selectedNode.id)}
			>
				● {$t('debug.breakpoint')}
			</button>
		{/if}
		{#if debugging}
			<button
				class="tb-btn rounded-lg border border-neutral-300 px-3 py-1 text-xs font-medium transition hover:bg-neutral-100"
				onclick={stopDebug}
			>
				⏹ {$t('debug.stop')}
			</button>
		{:else}
			<button
				class="tb-btn rounded-lg border border-neutral-300 px-3 py-1 text-xs font-medium transition hover:bg-neutral-100"
				title={$t('debug.title')}
				onclick={startDebug}
			>
				<span class="tb-icon">{@html svgIcon('bug') ?? ''}</span>
				{$t('debug.start')}
			</button>
		{/if}
		<button
			class="tb-btn rounded-lg bg-indigo-600 px-3.5 py-1 text-xs font-medium text-white transition hover:bg-indigo-500 disabled:opacity-40"
			title="Ctrl+Entrée"
			disabled={debugging}
			onclick={run}
		>
			<span class="tb-icon">{@html svgIcon('play') ?? ''}</span>
			{$t('editor.run')}
		</button>

		<!-- Annuler / rétablir : un seul jeu, tout en haut à droite (retour test 03) -->
		<div class="ml-1 flex gap-0.5 border-l border-neutral-200 pl-2">
			<button
				class="rounded-lg border border-neutral-200 px-2 py-1 text-sm text-neutral-500 transition hover:bg-neutral-100 disabled:opacity-30"
				onclick={undoEdit}
				disabled={!canUndo}
				title="{$t('canvas.undo')} (Ctrl+Z)"
			>
				↶
			</button>
			<button
				class="rounded-lg border border-neutral-200 px-2 py-1 text-sm text-neutral-500 transition hover:bg-neutral-100 disabled:opacity-30"
				onclick={redoEdit}
				disabled={!canRedo}
				title="{$t('canvas.redo')} (Ctrl+Y)"
			>
				↷
			</button>
		</div>
	</div>

	{#if debugging}
		<div
			class="flex items-center gap-2 border-b border-amber-200 bg-amber-50 px-3 py-1.5 text-xs text-amber-800"
		>
			<span class="font-medium">{$t('debug.title')}</span>
			<span class="text-amber-700">
				{#if debugPaused && debugNode}
					⏸ {$t('debug.paused_at')} <span class="font-mono">{debugNode}</span>
				{:else}
					<span class="animate-pulse">● {$t('debug.running')}</span>
				{/if}
			</span>
			<div class="flex-1"></div>
			<button
				class="rounded-lg border border-amber-300 bg-white px-2.5 py-0.5 font-medium transition hover:bg-amber-100 disabled:opacity-40"
				disabled={!debugPaused}
				onclick={stepDebug}
			>
				⤵ {$t('debug.step')}
			</button>
			<button
				class="rounded-lg border border-amber-300 bg-white px-2.5 py-0.5 font-medium transition hover:bg-amber-100 disabled:opacity-40"
				disabled={!debugPaused}
				onclick={continueDebug}
			>
				▶▶ {$t('debug.continue')}
			</button>
		</div>
	{/if}

	{#if error}
		<p class="border-b border-red-200 bg-red-50 px-3 py-1.5 text-xs text-red-700">{error}</p>
	{/if}

	<!-- Zone principale : bibliothèque | canvas | inspecteur -->
	<div class="flex min-h-0 flex-1">
		<div class:hidden={view !== 'visual'} class="contents">
			<NodeLibrary
				onAdd={addNode}
				collapsed={libraryCollapsed}
				onToggle={() => (libraryCollapsed = !libraryCollapsed)}
			/>
			<div class="relative min-w-0 flex-1">
				<div
					bind:this={canvasElement}
					class="editor-canvas absolute inset-0 bg-neutral-50"
					ondragover={(event) => {
						event.preventDefault();
						if (event.dataTransfer) event.dataTransfer.dropEffect = 'copy';
					}}
					ondrop={onDrop}
					role="application"
					aria-label="Canvas du pipeline"
				></div>
				<!-- Commandes du canvas (recadrage seul — l'undo/redo est dans la barre) -->
				<div class="absolute right-3 bottom-3 z-10 flex gap-1">
					<button
						class="rounded-lg border border-neutral-200 bg-white px-2.5 py-1 text-sm text-neutral-600 shadow-sm transition hover:bg-neutral-50"
						onclick={() => editorApi?.fitView()}
						title={$t('canvas.fit')}
					>
						⛶
					</button>
				</div>
			</div>

			<!-- Panneau droit (retour test 05) : toujours visible, rabattable.
			     La gouttière reste pour le rouvrir. -->
			<button
				class="flex w-6 shrink-0 items-center justify-center border-l border-neutral-200 bg-white text-neutral-400 transition hover:bg-neutral-50 hover:text-neutral-700"
				title={inspectorCollapsed ? $t('editor.inspector_expand') : $t('editor.inspector_collapse')}
				onclick={() => (inspectorCollapsed = !inspectorCollapsed)}
			>
				{inspectorCollapsed ? '‹' : '›'}
			</button>
			{#if !inspectorCollapsed}
				{#if selectedNode}
					{#key selectedNode.id}
						<NodeInspector
							node={selectedNode}
							onChange={() => {
								markDirty();
								if (selectedNode) editorApi?.refreshNode(selectedNode.id);
							}}
							breakpoint={breakpoints.has(selectedNode.id)}
							onToggleBreakpoint={() => selectedNode && toggleBreakpoint(selectedNode.id)}
							onRemove={removeSelected}
							onOpenConfig={() => {
								drawerTab = 'config';
								drawerOpen = true;
							}}
							templateId={templateId ?? null}
							{templateVars}
							onVarsChange={(next) => {
								templateVars = next;
								markDirty();
							}}
							onTest={(opts) => selectedNode && testNode(selectedNode.id, opts)}
						/>
					{/key}
				{:else}
					<!-- Sans sélection : vue pipeline (planification), toujours accessible -->
					<div
						class="flex w-72 shrink-0 flex-col overflow-auto border-l border-neutral-200 bg-white p-3"
					>
						<p class="mb-3 text-xs text-neutral-400">{$t('editor.inspector_hint')}</p>
						{#if templateId}
							<TriggersPanel {templateId} />
						{/if}
					</div>
				{/if}
			{/if}
		</div>

		{#if view === 'json'}
			<textarea
				bind:value={jsonContent}
				oninput={() => markDirty()}
				spellcheck="false"
				class="flex-1 resize-none bg-white p-4 font-mono text-xs leading-relaxed focus:outline-none"
			></textarea>
		{/if}
	</div>

	<!-- Drawer bas : config + console + données + historique -->
	<div class="border-t border-neutral-200 bg-white">
		<!-- Poignée de redimensionnement (retour test 05) -->
		{#if drawerOpen}
			<div
				class="h-1.5 w-full cursor-row-resize transition {drawerResizing
					? 'bg-indigo-400'
					: 'bg-transparent hover:bg-indigo-200'}"
				role="separator"
				aria-orientation="horizontal"
				title={$t('editor.drawer_resize')}
				onpointerdown={startDrawerResize}
			></div>
		{/if}
		<div class="flex items-center gap-1 px-2 py-1">
			<button
				class="rounded px-2 py-0.5 text-xs {drawerOpen && drawerTab === 'config'
					? 'bg-indigo-100 font-medium text-indigo-700'
					: 'text-neutral-400 hover:text-neutral-600'}"
				onclick={() => {
					const wasOpenHere = drawerOpen && drawerTab === 'config';
					drawerTab = 'config';
					drawerOpen = !wasOpenHere;
				}}
			>
				⚙ {$t('editor.config_tab')}
			</button>
			{#if issues.length > 0}
				<button
					class="rounded px-2 py-0.5 text-xs {drawerOpen && drawerTab === 'issues'
						? blockingIssues.length
							? 'bg-red-100 font-medium text-red-700'
							: 'bg-amber-100 font-medium text-amber-800'
						: blockingIssues.length
							? 'text-red-600 hover:text-red-700'
							: 'text-amber-700 hover:text-amber-800'}"
					onclick={() => {
						const wasOpenHere = drawerOpen && drawerTab === 'issues';
						drawerTab = 'issues';
						drawerOpen = !wasOpenHere;
					}}
				>
					⚠ {$t('issues.tab')} ({issues.length})
				</button>
			{/if}
			<button
				class="rounded px-2 py-0.5 text-xs {drawerOpen && drawerTab === 'console'
					? 'bg-neutral-100 font-medium'
					: 'text-neutral-400 hover:text-neutral-600'}"
				onclick={() => {
					const wasOpenHere = drawerOpen && drawerTab === 'console';
					drawerTab = 'console';
					drawerOpen = !wasOpenHere;
				}}
			>
				{$t('editor.logs')}
			</button>
			<button
				class="rounded px-2 py-0.5 text-xs {drawerOpen && drawerTab === 'data'
					? 'bg-neutral-100 font-medium'
					: 'text-neutral-400 hover:text-neutral-600'}"
				onclick={() => {
					drawerTab = 'data';
					drawerOpen = true;
				}}
			>
				{$t('editor.data')} ({Object.keys(previews).length})
			</button>
			<button
				class="rounded px-2 py-0.5 text-xs {drawerOpen && drawerTab === 'history'
					? 'bg-neutral-100 font-medium'
					: 'text-neutral-400 hover:text-neutral-600'}"
				onclick={() => {
					drawerTab = 'history';
					drawerOpen = true;
				}}
			>
				{$t('editor.executions')} ({executions.length})
			</button>
			<div class="flex-1"></div>
			{#if watching}
				<span class="font-mono text-xs text-neutral-400">{watching.slice(0, 8)}</span>
			{/if}
			<button
				class="px-2 text-xs text-neutral-400 hover:text-neutral-600"
				onclick={() => (drawerOpen = !drawerOpen)}
			>
				{drawerOpen ? '▾' : '▴'}
			</button>
		</div>

		{#if drawerOpen}
			<div class="overflow-auto border-t border-neutral-100" style="height:{drawerHeight}px">
				{#if drawerTab === 'config'}
					{#if selectedNode}
						{#key selectedNode.id}
							<NodeProperties
								node={selectedNode}
								layout="bottom"
								onChange={() => {
									markDirty();
									if (selectedNode) editorApi?.refreshNode(selectedNode.id);
								}}
								pinnedInput={pinnedInputs[selectedNode.id] ?? null}
								onRunNode={(opts) => selectedNode && runNode(selectedNode.id, opts)}
								onChangeType={(type) => selectedNode && changeNodeType(selectedNode.id, type)}
								currentTemplateId={templateId ?? null}
							/>
						{/key}
					{:else}
						<p class="p-6 text-center text-sm text-neutral-400">{$t('editor.config_pick')}</p>
					{/if}
				{:else if drawerTab === 'issues'}
					<ul class="divide-y divide-neutral-50 p-2 text-xs">
						{#each issues as issue (issue.nodeId + issue.message)}
							<li>
								<button
									class="flex w-full items-start gap-2 rounded px-2 py-1.5 text-left hover:bg-neutral-50"
									onclick={() => {
										editorApi?.selectNode(issue.nodeId);
										selectedNode = editorApi?.getNode(issue.nodeId) ?? null;
										drawerTab = 'config';
									}}
								>
									<span class={issue.severity === 'error' ? 'text-red-600' : 'text-amber-600'}>
										{issue.severity === 'error' ? '✗' : '⚠'}
									</span>
									<span class="min-w-0 flex-1">
										<span class="font-medium">{issueLabels[issue.nodeId] ?? issue.nodeId}</span>
										<span class="text-neutral-500"> — {issue.message}</span>
									</span>
									<span class="shrink-0 font-mono text-neutral-300">{issue.nodeId}</span>
								</button>
							</li>
						{/each}
					</ul>
				{:else if drawerTab === 'console'}
					<div class="flex h-full flex-col bg-zinc-900">
						<!-- Filtres : gravité + nœud (échelle zinc = terminal sombre constant) -->
						<div class="flex items-center gap-2 border-b border-zinc-800 px-3 py-1">
							<select
								bind:value={logLevelFilter}
								class="rounded bg-zinc-800 px-1.5 py-0.5 text-xs text-zinc-300 focus:outline-none"
							>
								<option value="all">{$t('console.all')}</option>
								<option value="errors">{$t('console.errors_only')}</option>
							</select>
							<select
								bind:value={logNodeFilter}
								class="rounded bg-zinc-800 px-1.5 py-0.5 text-xs text-zinc-300 focus:outline-none"
							>
								<option value="">{$t('console.all_nodes')}</option>
								{#each logNodeIds as id (id)}
									<option value={id}>{id}</option>
								{/each}
							</select>
							<span class="text-xs text-zinc-500">
								{visibleLines.length} / {(logs?.lines ?? []).length}
							</span>
						</div>
						<div class="flex-1 overflow-auto px-2 py-2 font-mono text-xs leading-relaxed">
							{#if visibleLines.length === 0}
								<p class="px-1 text-zinc-500">{$t('editor.console_empty')}</p>
							{:else}
								{#each visibleLines as line, index (index)}
									{#if typeof line.node_id === 'string' && line.node_id}
										<button
											class="block w-full rounded px-1 text-left {lineColor(
												line
											)} hover:bg-zinc-800"
											title={$t('console.goto_node')}
											onclick={() => focusNode(line.node_id as string)}
										>
											{logText(line)}
										</button>
									{:else}
										<p class="px-1 {lineColor(line)}">{logText(line)}</p>
									{/if}
								{/each}
							{/if}
						</div>
					</div>
				{:else if drawerTab === 'data'}
					<!-- Aperçu des données du nœud sélectionné (T-094) -->
					<div class="h-full overflow-auto p-3">
						{#if !selectedNode}
							<p class="p-6 text-center text-xs text-neutral-400">{$t('preview.pick_node')}</p>
						{:else if !previews[selectedNode.id]}
							<p class="p-6 text-center text-xs text-neutral-400">{$t('preview.empty')}</p>
						{:else}
							{@const preview = previews[selectedNode.id]}
							{@const columns = previewColumns(preview)}
							<p class="mb-2 text-xs text-neutral-400">
								<span class="font-medium text-neutral-600">{selectedNode.label}</span>
								· {preview.rows.length}
								{preview.rows.length === 1 ? $t('canvas.row') : $t('canvas.rows')}
								<span class="text-neutral-300">· {$t('preview.sample')}</span>
							</p>
							{#if preview.rows.length === 0}
								<p class="text-xs text-neutral-400">{$t('preview.no_rows')}</p>
							{:else}
								<table class="w-full text-xs">
									<thead>
										<tr
											class="border-b border-neutral-200 text-left text-xs text-neutral-400 uppercase"
										>
											{#if columns.length > 0}
												{#each columns as column (column)}
													<th class="px-2 py-1 font-medium">{column}</th>
												{/each}
											{:else}
												<th class="px-2 py-1 font-medium">valeur</th>
											{/if}
										</tr>
									</thead>
									<tbody class="font-mono">
										{#each preview.rows as row, index (index)}
											<tr class="border-b border-neutral-50 hover:bg-neutral-50">
												{#if columns.length > 0}
													{#each columns as column (column)}
														<td
															class="max-w-64 truncate px-2 py-1"
															title={previewCell(row, column)}
														>
															{previewCell(row, column)}
														</td>
													{/each}
												{:else}
													<td class="px-2 py-1">{previewCell(row, null)}</td>
												{/if}
											</tr>
										{/each}
									</tbody>
								</table>
							{/if}
						{/if}
					</div>
				{:else}
					<!-- Accès aux logs du pipeline depuis l'éditeur (retour test 05) -->
					{#if templateId}
						<div class="flex justify-end px-3 pt-2">
							<a
								class="text-xs text-indigo-600 hover:underline"
								href="/ops/logs?template={templateId}"
							>
								{$t('editor.open_logs')} →
							</a>
						</div>
					{/if}
					<ul class="divide-y divide-neutral-50 p-2">
						{#each executions as execution (execution.id)}
							<li class="flex items-center gap-2 py-1 text-xs">
								<button
									class="min-w-0 flex-1 truncate rounded px-2 py-1 text-left hover:bg-neutral-50 {watching ===
									execution.id
										? 'bg-neutral-50 font-medium'
										: ''}"
									onclick={() => watch(execution.id)}
								>
									<span class="font-medium {statusColor(execution.status)}"
										>{statusLabel($t, execution.status)}</span
									>
									<span class="ml-2 text-neutral-400">
										v{execution.version_number} · {new Date(execution.created_at).toLocaleString()}
										{#if execution.duration_ms != null}· {execution.duration_ms} ms{/if}
									</span>
								</button>
								<a
									class="shrink-0 rounded-lg border border-neutral-200 px-2 py-0.5 text-neutral-500 hover:bg-neutral-50"
									title={$t('editor.open_logs')}
									href="/ops/logs?execution={execution.id}"
								>
									☰
								</a>
								<!-- Reprise sans objet pour une exécution partielle de nœud -->
								{#if (execution.status === 'error' || execution.status === 'cancelled') && execution.trigger_type !== 'node'}
									<button
										class="shrink-0 rounded-lg border border-neutral-200 px-2 py-0.5 hover:bg-neutral-50"
										title={$t('editor.resume')}
										onclick={() => resumeExecution(execution.id)}
									>
										↻
									</button>
								{/if}
							</li>
						{:else}
							<li class="py-3 text-center text-xs text-neutral-400">
								{$t('editor.no_executions')}
							</li>
						{/each}
					</ul>
				{/if}
			</div>
		{/if}
	</div>
</div>

{#if templateId}
	<ShareModal {templateId} bind:open={shareOpen} />
	<ApiPublishModal
		{templateId}
		templateName={template?.name ?? ''}
		bind:open={apiOpen}
		onPublished={(p) => (published = p)}
	/>
{/if}

<style>
	.editor-canvas :global(> div) {
		width: 100%;
		height: 100%;
	}
	/* Boutons de la barre d'outils : icône SVG alignée avec le texte (retour 05) */
	.tb-btn {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
	}
	.tb-icon {
		display: inline-flex;
	}
	.tb-icon :global(svg) {
		width: 14px;
		height: 14px;
	}
</style>

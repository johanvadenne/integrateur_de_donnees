<script lang="ts">
	import { beforeNavigate, goto } from '$app/navigation';
	import { page } from '$app/state';
	import { onDestroy, onMount, untrack } from 'svelte';

	import { apiFetch } from '#lib/api/client.js';
	import type {
		Connection,
		ConnectionReadResult,
		ExecutionDetail,
		ExecutionListItem,
		ExecutionListResponse,
		ExecutionLogsResponse,
		Flow,
		NodeTestResult,
		RunAccepted
	} from '#lib/api/types.js';
	import ConnectionCreateDialog from '#lib/components/ConnectionCreateDialog.svelte';
	import PathBrowser from '#lib/components/PathBrowser.svelte';
	import SheetPickerDialog from '#lib/components/SheetPickerDialog.svelte';
	import ExecutionLogTree from '#lib/ops/ExecutionLogTree.svelte';
	import ExecutionStatusBadge from '#lib/ops/ExecutionStatusBadge.svelte';
	import { formatDuration, formatWhen, isTerminal, statusLabel } from '#lib/ops/status.js';
	import {
		isModuleKind,
		isProcessModule,
		isReadOnlyNode,
		isWriteOnlyNode,
		moduleDef,
		normalizeSheetNames,
		PALETTE_MODULES,
		type ConnectionMode,
		type ModuleKind
	} from '#lib/editor/catalog.js';
	import { clipboardSourceId } from '#lib/editor/clipboard-ui.js';
	import { linkTargetId } from '#lib/editor/link-ui.js';
	import ProcessPanel from '#lib/editor/config/ProcessPanel.svelte';
	import IoPanel from '#lib/editor/config/IoPanel.svelte';
	import ModuleEditorShell from '#lib/editor/shell/ModuleEditorShell.svelte';
	import {
		JOIN_TYPES,
		type AggMetric,
		type FieldDef,
		type FieldType,
		type IncomingMode,
		type JoinType,
		type ProcessTab,
		type SortKey,
		type SwitchCase,
		type TransformVar
	} from '#lib/editor/config/types.js';
	import type { PreviewTable } from '#lib/editor/shell/preview.js';
	import {
		collectDesignIssues,
		type DesignIssue
	} from '#lib/editor/design-issues.js';
	import ModuleIcon from '#lib/editor/ModuleIcon.svelte';
	import {
		createFlowEditor,
		normalizeGraph,
		type FlowEditor,
		type FlowGraphDoc
	} from '#lib/editor/rete.js';
	import { createWireFlash } from '#lib/editor/wireFlash.js';
	import {
		formatFromSpreadsheetPath,
		formatNeedsSheet,
		pathLooksSpreadsheet
	} from '#lib/editor/formats.js';
	import { startActivityKeepalive, stopActivityKeepalive, user } from '#lib/stores/auth.js';
	import { environment } from '#lib/stores/context.js';
	import {
		cacheFlow,
		getOpenFlows,
		openFlows,
		peekCachedFlow,
		warmFlowEditor
	} from '#lib/stores/openFlows.js';

	type RightPanel = null | 'info' | 'logs' | 'design';
	type FieldMapping = { source: string; target: string };
	type SepKey = 'comma' | 'semicolon' | 'colon' | 'tab' | 'pipe' | 'newline';
	type LogLevel = 'info' | 'success' | 'error';
	type RunLog = { id: string; at: string; level: LogLevel; message: string };
	type ClipboardModule = { type: ModuleKind; config: Record<string, unknown> };

	function cloneConfig(config: Record<string, unknown>): Record<string, unknown> {
		try {
			return JSON.parse(JSON.stringify(config ?? {})) as Record<string, unknown>;
		} catch {
			return { ...(config ?? {}) };
		}
	}

	/** structuredClone échoue sur les proxies $state stockés dans le graphe. */
	function cloneGraph(doc: FlowGraphDoc): FlowGraphDoc {
		try {
			return JSON.parse(JSON.stringify(doc)) as FlowGraphDoc;
		} catch {
			return {
				nodes: [...(doc.nodes ?? [])],
				edges: [...(doc.edges ?? [])],
				settings: doc.settings ? { ...doc.settings } : undefined
			};
		}
	}

	const FIELD_TYPES: { value: FieldType; label: string }[] = [
		{ value: 'string', label: 'Texte' },
		{ value: 'integer', label: 'Entier' },
		{ value: 'number', label: 'Nombre' },
		{ value: 'boolean', label: 'Booléen' },
		{ value: 'date', label: 'Date' }
	];

	const SEP_OPTIONS: { value: SepKey; label: string; char: string }[] = [
		{ value: 'comma', label: 'Virgule', char: ',' },
		{ value: 'semicolon', label: 'Point-virgule', char: ';' },
		{ value: 'colon', label: 'Deux-points', char: ':' },
		{ value: 'tab', label: 'Tabulation', char: '\t' },
		{ value: 'pipe', label: 'Barre |', char: '|' },
		{ value: 'newline', label: 'Ligne', char: '\n' }
	];

	let flow = $state<Flow | null>(null);
	let flowName = $state('');
	let flowDescription = $state('');
	let error = $state<string | null>(null);
	let busy = $state(false);
	let hydrating = $state(false);
	let saving = $state(false);
	let publishing = $state(false);
	let webhookInfo = $state<{
		id: string;
		enabled: boolean;
		url_path: string;
		created_at?: string;
		auth_mode?: string;
	} | null>(null);
	let webhookSecretOnce = $state<string | null>(null);
	let webhookBusy = $state(false);
	let webhookAuthMode = $state<'secret' | 'hmac'>('secret');
	let scheduleInfo = $state<{
		id: string;
		cron_expr: string;
		enabled: boolean;
		next_run_at?: string | null;
	} | null>(null);
	let scheduleCron = $state('*/15 * * * *');
	let scheduleBusy = $state(false);
	let running = $state(false);
	let dirty = $state(false);
	/** Fallback si dirty en meta mais draft session absent (quota / vieux onglet). */
	let sessionDraftLost = $state(false);
	/** Annonce SR pour navigation clavier du canvas. */
	let canvasAnnounce = $state('');
	/** Mode liaison clavier : source fixe, flèches = cible candidate. */
	let linkModeSourceId = $state<string | null>(null);
	let linkModeSourceMemo: string | null = null;
	let linkTargetMemo: string | null = null;
	let runLogs = $state<RunLog[]>([]);
	let maxArchivedLogs = $state(500);
	let logsMode = $state<'live' | 'history'>('live');
	let historyItems = $state<ExecutionListItem[]>([]);
	let historyBusy = $state(false);
	let liveExecutionId = $state<string | null>(null);
	let liveStatus = $state<string | null>(null);
	let selectedHistoryId = $state<string | null>(null);
	let selectedHistoryLogs = $state<ExecutionLogsResponse | null>(null);
	let selectedHistoryItem = $state<ExecutionListItem | null>(null);
	let historyDetailBusy = $state(false);
	let runPollTimer: ReturnType<typeof setTimeout> | null = null;
	let selectedId = $state<string | null>(null);

	const MAX_LOG_OPTIONS = [50, 100, 250, 500, 1000, 2000, 5000];
	let selectedLabel = $state('');
	let selectedKind = $state('');
	let selectedIsSource = $state(false);
	let selectedIsTarget = $state(false);
	let selectedIsConnection = $state(false);
	let selectedModuleType = $state<ModuleKind | null>(null);
	let selectedConnectionId = $state('');
	let selectedPath = $state('');
	let selectedFormat = $state('csv');
	let selectedSeparators = $state<SepKey[]>(['semicolon', 'newline']);
	let selectedSheet = $state('');
	let selectedSheets = $state<string[]>([]);
	let selectedXmlRowTag = $state('row');
	let selectedFixedWidths = $state('');
	let selectedHtmlTableIndex = $state('0');
	let selectedTable = $state('');
	let selectedQuery = $state('');
	let selectedLimit = $state('1000');
	let selectedTruncate = $state(false);
	let selectedConnectorMode = $state('');
	let selectedS3Path = $state('');
	let selectedIamRole = $state('');
	let selectedEosMode = $state('none');
	let selectedMongoDatabase = $state('');
	let selectedCollection = $state('');
	let selectedFilter = $state('{}');
	let selectedGraphqlSubscription = $state(false);
	let selectedRedisOperation = $state('keys');
	let selectedRedisKey = $state('');
	let selectedRedisPattern = $state('*');
	let selectedEsIndex = $state('');
	let selectedHttpMethod = $state('GET');
	let selectedItemsPath = $state('');
	let selectedPaginationMode = $state('none');
	let selectedPageParam = $state('offset');
	let selectedCursorPath = $state('next_cursor');
	let selectedMaxPages = $state('10');
	let connections = $state<Connection[]>([]);
	let createDialogOpen = $state(false);
	let pathBrowserOpen = $state(false);
	let sheetPickerOpen = $state(false);
	let sheetPickerSheets = $state<string[]>([]);
	let sheetPickerBusy = $state(false);
	let sheetPickerError = $state<string | null>(null);
	let processPopupTab = $state<ProcessTab>('entrants');
	let schemaFields = $state<FieldDef[]>([]);
	let incomingFields = $state<FieldDef[]>([]);
	let fieldMappings = $state<FieldMapping[]>([]);
	let filterExpression = $state('');
	let switchField = $state('');
	let switchCases = $state<SwitchCase[]>([]);
	let transformVars = $state<TransformVar[]>([]);
	let joinType = $state<JoinType>('inner');
	let joinLeftKey = $state('');
	let joinRightKey = $state('');
	let joinPrefixRight = $state(false);
	let joinRightPrefix = $state('');
	let joinLeftFields = $state<FieldDef[]>([]);
	let joinRightFields = $state<FieldDef[]>([]);
	let scriptLanguage = $state('javascript');
	let scriptSource = $state('');
	let scriptMode = $state<'row' | 'batch'>('batch');
	let filterLanguage = $state('javascript');
	let incomingMode = $state<IncomingMode>('all');
	let incomingSelection = $state<string[]>([]);
	let aggSubTab = $state<'groupby' | 'metrics'>('groupby');
	let sortKeys = $state<SortKey[]>([]);
	let dedupeKeys = $state<string[]>([]);
	let dedupeKeep = $state<'first' | 'last'>('first');
	let aggGroupBy = $state<string[]>([]);
	let aggMetrics = $state<AggMetric[]>([]);
	let ifExpression = $state('');
	let fieldsBusy = $state(false);
	let fieldsError = $state<string | null>(null);
	let dragSourceField = $state<string | null>(null);
	let rightPanel = $state<RightPanel>(null);
	let designIssues = $state<DesignIssue[]>([]);
	let testBusy = $state(false);
	let testPreview = $state<string | null>(null);
	let testTable = $state<PreviewTable | null>(null);
	let testError = $state<string | null>(null);
	let previewLimit = $state<10 | 100 | 1000>(10);
	let previewMode = $state<'brut' | 'tableau'>('tableau');
	let wireFlash = $state<string | null>(null);
	let shellEditorMode = $state<'docked' | 'expanded'>('docked');
	const wireFlashCtl = createWireFlash((msg) => {
		wireFlash = msg;
	});

	let historyPast = $state<FlowGraphDoc[]>([]);
	let historyFuture = $state<FlowGraphDoc[]>([]);
	let historyLocked = false;
	let committedGraph: FlowGraphDoc | null = null;
	let clipboard = $state<ClipboardModule | null>(null);
	/** Mémoires hors rune : raccourcis clavier (capture). */
	let clipboardMemo: ClipboardModule | null = null;
	let selectedIdMemo: string | null = null;

	const canUndo = $derived(historyPast.length > 0);
	const canRedo = $derived(historyFuture.length > 0);
	const designErrorCount = $derived(
		designIssues.filter((i) => i.severity === 'error').length
	);

	function mappingCount(sourceName: string): number {
		return fieldMappings.filter((m) => m.source === sourceName).length;
	}

	let rightCollapsed = $state(false);
	let canvasEl: HTMLDivElement | undefined = $state();
	let stageEl: HTMLElement | undefined = $state();
	let zoomPercent = $state(100);

	let editor: FlowEditor | null = null;
	let editorHost: HTMLDivElement | null = null;
	let loadedFlowId: string | null = null;
	let loadSeq = 0;
	let hydrateSeq = 0;

	function normalizeFields(raw: unknown): FieldDef[] {
		if (!Array.isArray(raw)) return [];
		return raw
			.map((item) => {
				if (typeof item === 'string') {
					const name = item.trim();
					return name ? { name, type: 'string' as FieldType } : null;
				}
				if (item && typeof item === 'object') {
					const obj = item as { name?: unknown; type?: unknown };
					const name = String(obj.name ?? '').trim();
					if (!name) return null;
					const type = FIELD_TYPES.some((t) => t.value === obj.type)
						? (obj.type as FieldType)
						: 'string';
					return { name, type };
				}
				return null;
			})
			.filter((f): f is FieldDef => !!f);
	}

	function normalizeSeparators(raw: unknown): SepKey[] {
		if (!Array.isArray(raw) || raw.length === 0) return ['semicolon', 'newline'];
		const allowed = new Set(SEP_OPTIONS.map((s) => s.value));
		const values = raw.map((v) => String(v) as SepKey).filter((v) => allowed.has(v));
		return values.length > 0 ? values : ['semicolon', 'newline'];
	}

	function normalizeMappings(raw: unknown): FieldMapping[] {
		if (!Array.isArray(raw)) return [];
		return raw
			.map((item) => {
				if (!item || typeof item !== 'object') return null;
				const obj = item as { source?: unknown; target?: unknown };
				const source = String(obj.source ?? '').trim();
				const target = String(obj.target ?? '').trim();
				if (!source || !target) return null;
				return { source, target };
			})
			.filter((m): m is FieldMapping => !!m);
	}

	function normalizeTransformVars(raw: unknown): TransformVar[] {
		if (!Array.isArray(raw)) return [];
		return raw
			.map((item) => {
				if (!item || typeof item !== 'object') return null;
				const obj = item as { name?: unknown; expression?: unknown };
				const name = String(obj.name ?? '').trim();
				if (!name) return null;
				return { name, expression: String(obj.expression ?? '') };
			})
			.filter((v): v is TransformVar => !!v);
	}

	function normalizeSwitchCases(raw: unknown): SwitchCase[] {
		if (!Array.isArray(raw)) return [];
		return raw
			.map((item) => {
				if (typeof item === 'string') {
					const value = item.trim();
					return value ? { value } : null;
				}
				if (!item || typeof item !== 'object') return null;
				const value = String((item as { value?: unknown }).value ?? '').trim();
				return value ? { value } : null;
			})
			.filter((c): c is SwitchCase => !!c);
	}

	function syncSelection(id: string | null) {
		// No-op si déjà désélectionné — évite une rafale d’écritures $state (boucles d’effets).
		if (id === null && selectedId === null && selectedModuleType === null) {
			selectedIdMemo = null;
			return;
		}
		const linking = linkModeSourceMemo ?? linkModeSourceId;
		if (linking && id !== linking) clearLinkMode();
		selectedId = id;
		selectedIdMemo = id;
		const node = id ? editor?.getNode(id) : undefined;
		selectedLabel = node ? String(node.config?.label ?? node.label) : '';
		selectedIsConnection = node?.nodeType === 'connection';
		const ioRead = node ? isReadOnlyNode(node.nodeType, node.config) : false;
		const ioWrite = node ? isWriteOnlyNode(node.nodeType, node.config) : false;
		selectedIsSource = ioRead;
		selectedIsTarget = ioWrite;
		selectedModuleType = node?.nodeType ?? null;
		selectedKind = node ? moduleDef(node.nodeType).label : '';
		selectedConnectionId = node ? String(node.config?.connection_id ?? '') : '';
		selectedPath = node ? String(node.config?.path ?? '') : '';
		selectedFormat = node ? String(node.config?.format ?? 'csv') : 'csv';
		selectedSeparators = normalizeSeparators(node?.config?.separators);
		selectedSheets = node ? normalizeSheetNames(node.config?.sheets) : [];
		selectedSheet = node
			? String(node.config?.sheet ?? selectedSheets[0] ?? '')
			: '';
		selectedXmlRowTag = node
			? String(node.config?.xml_row_tag ?? 'row').trim() || 'row'
			: 'row';
		selectedFixedWidths = node
			? Array.isArray(node.config?.fixed_widths)
				? (node.config.fixed_widths as unknown[]).join(',')
				: String(node.config?.fixed_widths ?? '')
			: '';
		selectedHtmlTableIndex = node
			? String(node.config?.html_table_index ?? '0')
			: '0';
		selectedTable = node
			? String(node.config?.table ?? node.config?.topic ?? node.config?.queue ?? '')
			: '';
		selectedQuery = node ? String(node.config?.query ?? '') : '';
		selectedLimit = node
			? node.config?.limit != null
				? String(node.config.limit)
				: '1000'
			: '1000';
		selectedTruncate = node ? Boolean(node.config?.truncate) : false;
		selectedConnectorMode = node
			? String(node.config?.mode ?? node.config?.redshift_mode ?? node.config?.api_mode ?? '')
			: '';
		if (selectedConnectorMode === 'subscription') selectedConnectorMode = '';
		selectedS3Path = node ? String(node.config?.s3_path ?? '') : '';
		selectedIamRole = node ? String(node.config?.iam_role ?? '') : '';
		selectedEosMode = node ? String(node.config?.eos_mode ?? 'none') : 'none';
		selectedMongoDatabase = node ? String(node.config?.database ?? '') : '';
		selectedCollection = node ? String(node.config?.collection ?? '') : '';
		selectedFilter = node
			? String(node.config?.variables ?? node.config?.filter ?? '{}')
			: '{}';
		selectedGraphqlSubscription = node
			? String(node.config?.mode ?? '').toLowerCase() === 'subscription'
			: false;
		selectedRedisOperation = node
			? String(
					node.config?.redis_operation ??
						(selectedIsTarget ? 'set' : 'keys')
				)
			: 'keys';
		selectedRedisKey = node ? String(node.config?.key ?? '') : '';
		selectedRedisPattern = node ? String(node.config?.pattern ?? '*') : '*';
		selectedEsIndex = node ? String(node.config?.index ?? '') : '';
		selectedHttpMethod = node
			? String(node.config?.method ?? (selectedIsTarget ? 'POST' : 'GET'))
			: 'GET';
		selectedItemsPath = node ? String(node.config?.items_path ?? '') : '';
		const pag = node?.config?.pagination as Record<string, unknown> | undefined;
		selectedPaginationMode = String(pag?.mode ?? 'none');
		selectedPageParam = String(pag?.page_param ?? 'offset');
		selectedCursorPath = String(pag?.cursor_path ?? 'next_cursor');
		selectedMaxPages = String(pag?.max_pages ?? '10');
		processPopupTab = 'entrants';
		schemaFields = normalizeFields(node?.config?.fields);
		fieldMappings = normalizeMappings(node?.config?.mappings);
		switchField = String(node?.config?.field ?? '');
		switchCases = normalizeSwitchCases(node?.config?.cases);
		transformVars = normalizeTransformVars(
			node?.config?.variables ?? node?.config?.rules
		);
		joinType = normalizeJoinType(node?.config?.join_type);
		joinLeftKey = String(node?.config?.left_key ?? '');
		joinRightKey = String(node?.config?.right_key ?? '');
		joinPrefixRight = Boolean(node?.config?.prefix_right);
		joinRightPrefix = String(node?.config?.right_prefix ?? '').trim();
		scriptLanguage = String(node?.config?.language ?? 'javascript') || 'javascript';
		scriptSource = String(node?.config?.source ?? '');
		scriptMode =
			node?.nodeType === 'script' && String(node?.config?.mode ?? 'batch') === 'row'
				? 'row'
				: 'batch';
		sortKeys =
			node?.nodeType === 'sort' ? normalizeSortKeys(node?.config?.keys) : [];
		dedupeKeys =
			node?.nodeType === 'deduplicate' ? normalizeStringList(node?.config?.keys) : [];
		dedupeKeep = String(node?.config?.keep ?? 'first') === 'last' ? 'last' : 'first';
		aggGroupBy = normalizeStringList(node?.config?.group_by);
		aggMetrics = normalizeAggMetrics(node?.config?.metrics);
		filterExpression =
			node?.nodeType === 'filter' ? String(node?.config?.expression ?? '') : '';
		filterLanguage =
			node?.nodeType === 'filter'
				? String(node?.config?.language ?? 'expression') || 'expression'
				: 'expression';
		incomingMode = normalizeIncomingMode(node?.config?.incoming_mode);
		incomingSelection = normalizeStringList(node?.config?.incoming_fields);
		aggSubTab = 'groupby';
		ifExpression =
			node?.nodeType === 'if_else' ? String(node?.config?.expression ?? '') : '';
		fieldsError = null;
		dragSourceField = null;
		testPreview = null;
		testTable = null;
		testError = null;
		incomingFields =
			id && (ioWrite || isProcessModule(node?.nodeType))
				? collectIncomingFields(id)
				: [];
		refreshJoinFields(id, node?.nodeType);
		pruneMappings();
	}

	async function onConnectionModeChange(mode: ConnectionMode) {
		if (!editor || !selectedId || !selectedIsConnection) return;
		const node = editor.getNode(selectedId);
		if (!node) return;
		node.config = {
			...node.config,
			mode,
			operation: mode
		};
		selectedIsSource = mode === 'read';
		selectedIsTarget = mode === 'write';
		await editor.syncNodePorts(selectedId);
		if (mode === 'write') {
			incomingFields = collectIncomingFields(selectedId);
			pruneMappings();
		} else {
			incomingFields = [];
		}
		persistSelectedConfig();
	}

	function normalizeJoinType(raw: unknown): JoinType {
		const v = String(raw ?? 'inner');
		return JOIN_TYPES.some((t) => t.value === v) ? (v as JoinType) : 'inner';
	}

	function normalizeStringList(raw: unknown): string[] {
		if (!Array.isArray(raw)) return [];
		return raw
			.map((item) => String(item ?? '').trim())
			.filter((s) => !!s);
	}

	function normalizeSortKeys(raw: unknown): SortKey[] {
		if (!Array.isArray(raw)) return [];
		return raw
			.map((item) => {
				if (!item || typeof item !== 'object') return null;
				const obj = item as { field?: unknown; dir?: unknown };
				const field = String(obj.field ?? '').trim();
				if (!field) return null;
				const dir = String(obj.dir ?? 'asc') === 'desc' ? 'desc' : 'asc';
				return { field, dir } as SortKey;
			})
			.filter((k): k is SortKey => !!k);
	}

	function normalizeAggMetrics(raw: unknown): AggMetric[] {
		if (!Array.isArray(raw)) return [];
		const fns = new Set(['count', 'sum', 'avg', 'min', 'max']);
		return raw
			.map((item) => {
				if (!item || typeof item !== 'object') return null;
				const obj = item as { fn?: unknown; field?: unknown; as?: unknown };
				const fn = String(obj.fn ?? 'count');
				if (!fns.has(fn)) return null;
				const field = String(obj.field ?? '').trim();
				const as = String(obj.as ?? '').trim() || (field ? `${fn}_${field}` : fn);
				return { fn: fn as AggMetric['fn'], field, as };
			})
			.filter((m): m is AggMetric => !!m);
	}

	function refreshJoinFields(id: string | null, type: string | null | undefined) {
		if (id && type === 'join') {
			joinLeftFields = collectIncomingFieldsFromPort(id, 'left');
			joinRightFields = collectIncomingFieldsFromPort(id, 'right');
		} else {
			joinLeftFields = [];
			joinRightFields = [];
		}
	}

	function snapshotGraph(): FlowGraphDoc | null {
		if (!editor) return null;
		return cloneGraph(editor.serialize());
	}

	function recordHistory() {
		if (!editor || historyLocked) return;
		const current = snapshotGraph();
		if (!current) return;
		if (committedGraph && JSON.stringify(committedGraph) !== JSON.stringify(current)) {
			historyPast = [...historyPast.slice(-49), committedGraph];
			historyFuture = [];
		}
		committedGraph = current;
		dirty = true;
		refreshDesignIssues();
	}

	function refreshDesignIssues() {
		designIssues = collectDesignIssues(
			editor,
			new Set(connections.map((c) => c.id))
		);
	}

	async function restoreGraph(doc: FlowGraphDoc) {
		if (!editor) return;
		historyLocked = true;
		try {
			const selected = selectedId;
			await editor.load(doc, { fit: false });
			if (selected && editor.getNode(selected)) {
				editor.selectNode(selected);
				syncSelection(selected);
			} else {
				syncSelection(null);
			}
			committedGraph = cloneGraph(editor.serialize());
			clipboardSourceId.update((id) => (id && editor?.getNode(id) ? id : null));
			dirty = true;
			refreshDesignIssues();
		} finally {
			historyLocked = false;
		}
	}

	async function undo() {
		if (!editor || !committedGraph || historyPast.length === 0) return;
		const previous = historyPast[historyPast.length - 1];
		historyPast = historyPast.slice(0, -1);
		historyFuture = [...historyFuture, committedGraph];
		await restoreGraph(previous);
	}

	async function redo() {
		if (!editor || !committedGraph || historyFuture.length === 0) return;
		const next = historyFuture[historyFuture.length - 1];
		historyFuture = historyFuture.slice(0, -1);
		historyPast = [...historyPast, committedGraph];
		await restoreGraph(next);
	}

	function copySelected(): boolean {
		const id = selectedIdMemo ?? selectedId;
		if (!editor || !id) return false;
		const node = editor.getNode(id);
		if (!node) return false;
		const payload: ClipboardModule = {
			type: node.nodeType,
			config: cloneConfig(node.config ?? {})
		};
		clipboardMemo = payload;
		clipboard = payload;
		clipboardSourceId.set(id);
		return true;
	}

	async function pasteClipboard(): Promise<boolean> {
		const clip = clipboardMemo ?? clipboard;
		if (!editor || !clip) return false;
		try {
			const baseLabel = String(clip.config.label ?? clip.type);
			const config = {
				...cloneConfig(clip.config),
				label: `${baseLabel} (copie)`
			};
			const anchor = selectedIdMemo ?? selectedId;
			const pos = anchor ? editor.getNodePosition(anchor) : null;
			const id = await editor.addNodeClone(
				clip.type,
				config,
				pos ? { x: pos.x + 56, y: pos.y + 56 } : undefined
			);
			editor.selectNode(id);
			syncSelection(id);
			recordHistory();
			return true;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
			return false;
		}
	}

	async function duplicateSelected(): Promise<boolean> {
		const id = selectedIdMemo ?? selectedId;
		if (!editor || !id) return false;
		try {
			const newId = await editor.duplicateNode(id);
			if (!newId) {
				error = 'Impossible de dupliquer ce module.';
				return false;
			}
			editor.selectNode(newId);
			syncSelection(newId);
			recordHistory();
			return true;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
			return false;
		}
	}

	function hasTextSelection(el: HTMLInputElement | HTMLTextAreaElement): boolean {
		return (
			typeof el.selectionStart === 'number' &&
			typeof el.selectionEnd === 'number' &&
			el.selectionStart !== el.selectionEnd
		);
	}

	function isFormField(target: EventTarget | null): boolean {
		if (!(target instanceof HTMLElement)) return false;
		if (target.isContentEditable) return true;
		const tag = target.tagName;
		return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT';
	}

	/** true = laisser le navigateur gérer le raccourci (édition texte). */
	function isTypingTarget(target: EventTarget | null, key: string): boolean {
		if (!(target instanceof HTMLElement)) return false;
		if (target.isContentEditable) return true;
		const tag = target.tagName;
		const inField = tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT';
		if (key === 'delete' || key === 'backspace' || key === 'enter') return inField;
		if (!inField) return false;
		if (tag === 'SELECT') return key !== 'd';
		// Dans un champ texte : Ctrl+C/V/X/A/Z/Y = natif (jamais copy module).
		if (key === 'c' || key === 'v' || key === 'x' || key === 'a' || key === 'z' || key === 'y') {
			return true;
		}
		return false;
	}

	function fileNameFromPath(path: string): string {
		const parts = path.trim().split(/[/\\]/).filter(Boolean);
		return parts[parts.length - 1] ?? path.trim();
	}

	function extractNamesFromPreview(preview: unknown, format: string, seps: SepKey[]): string[] {
		if (preview && typeof preview === 'object') {
			const rows = (preview as { rows?: unknown }).rows;
			if (Array.isArray(rows) && rows.length > 0 && Array.isArray(rows[0])) {
				return (rows[0] as unknown[]).map((c) => String(c).trim()).filter(Boolean);
			}
			const fields = (preview as { fields?: unknown }).fields;
			if (Array.isArray(fields)) {
				return fields.map((c) => String(c).trim()).filter(Boolean);
			}
		}
		if (format === 'csv' || format === 'json' || format === 'jsonl') {
			if (format === 'csv') return [];
		}

		const rawText =
			preview && typeof preview === 'object' && 'raw' in (preview as object)
				? String((preview as { raw: unknown }).raw ?? '')
				: typeof preview === 'string'
					? preview
					: '';
		if (!rawText.trim()) return [];

		if (format === 'json') {
			try {
				const parsed = JSON.parse(rawText);
				const obj = Array.isArray(parsed) ? parsed[0] : parsed;
				if (obj && typeof obj === 'object') return Object.keys(obj as object);
			} catch {
				return [];
			}
			return [];
		}
		if (format === 'jsonl') {
			const line = rawText.split(/\r?\n/).find((l) => l.trim());
			if (!line) return [];
			try {
				const obj = JSON.parse(line);
				if (obj && typeof obj === 'object') return Object.keys(obj as object);
			} catch {
				return [];
			}
			return [];
		}

		const colSep =
			SEP_OPTIONS.find((s) => seps.includes(s.value) && s.value !== 'newline')?.char ?? ',';
		const useNewline = seps.includes('newline');
		const firstLine = (useNewline ? rawText.split(/\r?\n/)[0] : rawText) ?? '';
		return firstLine
			.split(colSep)
			.map((c) => c.trim())
			.filter(Boolean);
	}

	function mergeFieldTypes(names: string[], previous: FieldDef[]): FieldDef[] {
		return names.map((name) => {
			const prev = previous.find((p) => p.name === name);
			return { name, type: prev?.type ?? 'string' };
		});
	}

	function fieldsFromProducer(
		sourceId: string,
		visited: Set<string>
	): FieldDef[] {
		if (!editor) return [];
		const source = editor.getNode(sourceId);
		if (!source) return [];
		const direct = normalizeFields(source.config?.fields);
		const vars = normalizeTransformVars(source.config?.variables);
		if (direct.length > 0) return direct;
		if (vars.length > 0) {
			return [
				...collectIncomingFields(source.id, visited),
				...vars.map((v) => ({ name: v.name, type: 'string' as FieldType }))
			];
		}
		return collectIncomingFields(source.id, visited);
	}

	function collectIncomingFields(
		nodeId: string,
		visited: Set<string> = new Set()
	): FieldDef[] {
		if (!editor || visited.has(nodeId)) return [];
		visited.add(nodeId);
		const seen = new Set<string>();
		const out: FieldDef[] = [];
		for (const edge of editor.getConnections()) {
			if (edge.target !== nodeId) continue;
			for (const field of fieldsFromProducer(edge.source, visited)) {
				if (seen.has(field.name)) continue;
				seen.add(field.name);
				out.push(field);
			}
		}
		return out;
	}

	function collectIncomingFieldsFromPort(
		nodeId: string,
		port: string,
		visited: Set<string> = new Set()
	): FieldDef[] {
		if (!editor || visited.has(nodeId)) return [];
		visited.add(nodeId);
		const seen = new Set<string>();
		const out: FieldDef[] = [];
		for (const edge of editor.getConnections()) {
			if (edge.target !== nodeId) continue;
			const input = edge.targetInput ?? 'input';
			if (input !== port) continue;
			for (const field of fieldsFromProducer(edge.source, new Set(visited))) {
				if (seen.has(field.name)) continue;
				seen.add(field.name);
				out.push(field);
			}
		}
		return out;
	}

	function pruneMappings() {
		const incoming = new Set(incomingFields.map((f) => f.name));
		const targets = new Set(schemaFields.map((f) => f.name));
		fieldMappings = fieldMappings.filter(
			(m) => incoming.has(m.source) && targets.has(m.target)
		);
	}

	function mappedSourceFor(targetName: string): string | null {
		return fieldMappings.find((m) => m.target === targetName)?.source ?? null;
	}

	function assignMapping(sourceName: string, targetName: string) {
		// Un champ source peut alimenter plusieurs cibles ; une cible n’a qu’une source.
		fieldMappings = [
			...fieldMappings.filter((m) => m.target !== targetName),
			{ source: sourceName, target: targetName }
		];
		persistSelectedConfig();
	}

	function clearMapping(targetName: string) {
		fieldMappings = fieldMappings.filter((m) => m.target !== targetName);
		persistSelectedConfig();
	}

	function clearAllMappings() {
		fieldMappings = [];
		persistSelectedConfig();
	}

	function normalizeKey(value: string): string {
		return value
			.normalize('NFD')
			.replace(/[\u0300-\u036f]/g, '')
			.toLowerCase()
			.replace(/[^a-z0-9]+/g, '');
	}

	function levenshtein(a: string, b: string): number {
		const m = a.length;
		const n = b.length;
		const dp = Array.from({ length: m + 1 }, () => Array(n + 1).fill(0));
		for (let i = 0; i <= m; i++) dp[i][0] = i;
		for (let j = 0; j <= n; j++) dp[0][j] = j;
		for (let i = 1; i <= m; i++) {
			for (let j = 1; j <= n; j++) {
				const cost = a[i - 1] === b[j - 1] ? 0 : 1;
				dp[i][j] = Math.min(dp[i - 1][j] + 1, dp[i][j - 1] + 1, dp[i - 1][j - 1] + cost);
			}
		}
		return dp[m][n];
	}

	function addSchemaField() {
		schemaFields = [...schemaFields, { name: '', type: 'string' }];
	}

	function updateSchemaField(index: number, patch: Partial<FieldDef>) {
		schemaFields = schemaFields.map((f, i) => (i === index ? { ...f, ...patch } : f));
		if (patch.type !== undefined) persistSelectedConfig();
	}

	function removeSchemaField(index: number) {
		schemaFields = schemaFields.filter((_, i) => i !== index);
		persistSelectedConfig();
	}

	function autoMapExact() {
		const next: FieldMapping[] = [];
		for (const target of schemaFields) {
			const match = incomingFields.find(
				(src) => src.name.trim().toLowerCase() === target.name.trim().toLowerCase()
			);
			if (match) next.push({ source: match.name, target: target.name });
		}
		fieldMappings = next;
		persistSelectedConfig();
	}

	function autoMapApproximate() {
		const next: FieldMapping[] = [];
		for (const target of schemaFields) {
			const tKey = normalizeKey(target.name);
			let best: { name: string; score: number } | null = null;
			for (const src of incomingFields) {
				const sKey = normalizeKey(src.name);
				if (!sKey || !tKey) continue;
				if (sKey === tKey) {
					best = { name: src.name, score: 0 };
					break;
				}
				const dist = levenshtein(sKey, tKey);
				const maxLen = Math.max(sKey.length, tKey.length);
				const ratio = dist / maxLen;
				const contains =
					sKey.includes(tKey) || tKey.includes(sKey) ? Math.min(ratio, 0.34) : ratio;
				if (contains <= 0.4 && (!best || contains < best.score)) {
					best = { name: src.name, score: contains };
				}
			}
			if (best) next.push({ source: best.name, target: target.name });
		}
		fieldMappings = next;
		persistSelectedConfig();
	}

	function onIncomingDragStart(e: DragEvent, fieldName: string) {
		dragSourceField = fieldName;
		e.dataTransfer?.setData('text/plain', fieldName);
		if (e.dataTransfer) e.dataTransfer.effectAllowed = 'link';
	}

	function onTargetDrop(e: DragEvent, targetName: string) {
		e.preventDefault();
		const sourceName = e.dataTransfer?.getData('text/plain') || dragSourceField;
		dragSourceField = null;
		if (!sourceName) return;
		assignMapping(sourceName, targetName);
	}

	function toggleSeparator(sep: SepKey) {
		if (selectedSeparators.includes(sep)) {
			if (selectedSeparators.length === 1) return;
			selectedSeparators = selectedSeparators.filter((s) => s !== sep);
		} else {
			selectedSeparators = [...selectedSeparators, sep];
		}
		schemaFields = [];
		persistSelectedConfig();
	}

	function setFieldType(index: number, type: FieldType) {
		schemaFields = schemaFields.map((f, i) => (i === index ? { ...f, type } : f));
		persistSelectedConfig();
	}

	function nodeAnnounceLabel(id: string): string {
		const node = editor?.getNode(id);
		return String(node?.config?.label ?? node?.label ?? id.slice(0, 8));
	}

	function clearLinkMode() {
		linkModeSourceId = null;
		linkModeSourceMemo = null;
		linkTargetMemo = null;
		linkTargetId.set(null);
	}

	function setLinkTarget(id: string | null) {
		linkTargetMemo = id;
		linkTargetId.set(id);
	}

	function enterLinkMode(sourceId: string): boolean {
		if (!editor) return false;
		const source = editor.getNode(sourceId);
		if (!source || Object.keys(source.outputs).length === 0) {
			canvasAnnounce = 'Pas de sortie';
			return false;
		}
		const candidates = editor.listLinkCandidates(sourceId);
		if (candidates.length === 0) {
			canvasAnnounce = 'Aucune cible';
			return false;
		}
		linkModeSourceId = sourceId;
		linkModeSourceMemo = sourceId;
		const initial =
			editor.findAdjacentAmong(candidates, sourceId, 'right') ?? candidates[0] ?? null;
		setLinkTarget(initial);
		canvasAnnounce = initial
			? `Liaison → ${nodeAnnounceLabel(initial)}`
			: 'Mode liaison';
		return true;
	}

	function exitLinkMode(announce?: string) {
		clearLinkMode();
		if (announce) canvasAnnounce = announce;
	}

	function onEditorKeydown(e: KeyboardEvent) {
		const key = e.key.toLowerCase();
		const mod = e.metaKey || e.ctrlKey;
		const sel = selectedIdMemo ?? selectedId;
		const linking = linkModeSourceMemo ?? linkModeSourceId;

		if (key === 'escape') {
			if (linking && !isTypingTarget(e.target, 'escape')) {
				e.preventDefault();
				e.stopPropagation();
				exitLinkMode('Liaison annulée');
				return;
			}
			if (shellEditorMode === 'expanded') {
				e.preventDefault();
				e.stopPropagation();
				shellEditorMode = 'docked';
				return;
			}
			if (sel && !isTypingTarget(e.target, 'escape')) {
				e.preventDefault();
				e.stopPropagation();
				closeNodePopup();
				return;
			}
		}

		if (!mod && key === 'enter' && linking) {
			if (isFormField(e.target)) return;
			const dest = linkTargetMemo;
			const src = linking;
			if (!editor || !dest || !src) return;
			e.preventDefault();
			e.stopPropagation();
			void editor.connectNodes(src, dest).then((ok) => {
				if (ok) {
					exitLinkMode(`Relié → ${nodeAnnounceLabel(dest)}`);
				} else {
					canvasAnnounce = 'Liaison refusée';
				}
			});
			return;
		}

		if (mod && key === 'enter') {
			if (!sel || isTypingTarget(e.target, 'enter')) return;
			e.preventDefault();
			e.stopPropagation();
			void runSelectedModuleTest();
			return;
		}

		if (key === 'delete' || key === 'backspace') {
			if (isTypingTarget(e.target, key === 'backspace' ? 'backspace' : 'delete')) return;
			if (linking) {
				e.preventDefault();
				e.stopPropagation();
				exitLinkMode('Liaison annulée');
				return;
			}
			const ids = editor?.getSelectedIds() ?? (sel ? [sel] : []);
			if (ids.length === 0) return;
			e.preventDefault();
			e.stopPropagation();
			void removeSelected();
			return;
		}

		// Mode liaison : flèches déplacent le surlignage cible.
		if (
			linking &&
			!mod &&
			!e.shiftKey &&
			!isTypingTarget(e.target, 'backspace') &&
			(key === 'arrowleft' ||
				key === 'arrowright' ||
				key === 'arrowup' ||
				key === 'arrowdown')
		) {
			if (!editor) return;
			const dir =
				key === 'arrowleft'
					? 'left'
					: key === 'arrowright'
						? 'right'
						: key === 'arrowup'
							? 'up'
							: 'down';
			e.preventDefault();
			e.stopPropagation();
			const candidates = editor.listLinkCandidates(linking);
			if (candidates.length === 0) {
				exitLinkMode('Aucune cible');
				return;
			}
			const next =
				editor.findAdjacentAmong(candidates, linkTargetMemo ?? linking, dir) ??
				candidates[0] ??
				null;
			if (next) {
				setLinkTarget(next);
				canvasAnnounce = `Liaison → ${nodeAnnounceLabel(next)}`;
			}
			return;
		}

		// Navigation / nudge canvas (P1-4 a11y) — hors champs texte.
		if (
			!mod &&
			!isTypingTarget(e.target, 'backspace') &&
			(key === 'arrowleft' ||
				key === 'arrowright' ||
				key === 'arrowup' ||
				key === 'arrowdown')
		) {
			if (!editor) return;
			if (linking) return;
			const dir =
				key === 'arrowleft'
					? 'left'
					: key === 'arrowright'
						? 'right'
						: key === 'arrowup'
							? 'up'
							: 'down';
			e.preventDefault();
			e.stopPropagation();
			if (e.shiftKey && sel) {
				const step = e.altKey ? 4 : 16;
				const dx = dir === 'left' ? -step : dir === 'right' ? step : 0;
				const dy = dir === 'up' ? -step : dir === 'down' ? step : 0;
				void editor.nudgeNode(sel, dx, dy).then(() => {
					recordHistory();
					canvasAnnounce = `Module déplacé`;
				});
				return;
			}
			const next = editor.selectAdjacent(sel, dir);
			if (next) {
				syncSelection(next);
				canvasAnnounce = `Sélection : ${nodeAnnounceLabel(next)}`;
			}
			return;
		}

		// Entrée mode liaison (sortie primaire → cible).
		if (!mod && key === 'c' && !e.altKey && !e.shiftKey) {
			if (isTypingTarget(e.target, 'c')) return;
			if (!sel || !editor) return;
			e.preventDefault();
			e.stopPropagation();
			if (linking === sel) {
				exitLinkMode('Liaison annulée');
				return;
			}
			enterLinkMode(sel);
			return;
		}

		if (!mod) return;
		if (isTypingTarget(e.target, key)) return;
		if (key === 'a') {
			e.preventDefault();
			e.stopPropagation();
			void editor?.selectAll();
			return;
		}
		if (key === 'z' && !e.shiftKey) {
			e.preventDefault();
			e.stopPropagation();
			void undo();
			return;
		}
		if (key === 'y' || (key === 'z' && e.shiftKey)) {
			e.preventDefault();
			e.stopPropagation();
			void redo();
			return;
		}
		if (key === 'c') {
			if (!sel) return;
			e.preventDefault();
			e.stopPropagation();
			copySelected();
			return;
		}
		if (key === 'v') {
			if (!(clipboardMemo ?? clipboard)) return;
			e.preventDefault();
			e.stopPropagation();
			void pasteClipboard();
			return;
		}
		if (key === 'd') {
			if (!sel) return;
			e.preventDefault();
			e.stopPropagation();
			void duplicateSelected();
			return;
		}
		if (key === 's') {
			e.preventDefault();
			e.stopPropagation();
			if (dirty) void saveAll();
		}
	}

	function onBeforeUnload(e: BeforeUnloadEvent) {
		if (!dirty) return;
		e.preventDefault();
		e.returnValue = '';
	}

	beforeNavigate(({ from }) => {
		const fromId = from?.params?.id;
		if (!fromId || !editor) return;
		clearRunPoll();
		const stillOpen = getOpenFlows().tabs.some((t) => t.id === fromId);
		if (!stillOpen) {
			openFlows.clearDraft(fromId);
			return;
		}
		// Toujours snapshotter : bascule d’onglet instantanée + graphe non perdu.
		openFlows.stashDraft(fromId, cloneGraph(editor.serialize()));
		openFlows.setDirty(fromId, dirty);
		if (flowName.trim()) openFlows.rename(fromId, flowName.trim());
	});

	onMount(() => {
		if (!$user) {
			goto('/login');
			return;
		}
		if (!$environment) {
			goto('/onboarding');
			return;
		}
		startActivityKeepalive();
		window.addEventListener('keydown', onEditorKeydown, true);
		window.addEventListener('beforeunload', onBeforeUnload);
		void loadConnections();
	});

	$effect(() => {
		const id = page.params.id;
		const authed = !!$user && !!$environment;
		const already = flow?.id === id;
		if (!authed || !id) {
			busy = false;
			return;
		}
		if (already) {
			busy = false;
			return;
		}
		// Hors du graphe d’effets : loadFlow mute beaucoup d’état (sinon effect_update_depth_exceeded).
		queueMicrotask(() => {
			if (page.params.id !== id) return;
			untrack(() => {
				clearRunPoll();
				running = false;
				liveExecutionId = null;
				void loadFlow(id);
			});
		});
	});

	$effect(() => {
		const id = page.params.id;
		const isDirty = dirty;
		if (!id || flow?.id !== id) return;
		untrack(() => openFlows.setDirty(id, isDirty));
	});

	onDestroy(() => {
		stopActivityKeepalive();
		window.removeEventListener('keydown', onEditorKeydown, true);
		window.removeEventListener('beforeunload', onBeforeUnload);
		wireFlashCtl.destroy();
		clearRunPoll();
		clipboardSourceId.set(null);
		clearLinkMode();
		editor?.destroy();
		editor = null;
		editorHost = null;
	});

	async function loadConnections() {
		if (!$environment) return;
		try {
			connections = await apiFetch<Connection[]>(
				`/api/environments/${$environment.id}/connections`
			);
		} catch {
			connections = [];
		}
		refreshDesignIssues();
	}

	function showWireFlash(message: string) {
		wireFlashCtl.show(message);
	}

	async function ensureEditor() {
		if (!canvasEl) return;
		if (editor && editorHost === canvasEl) return;
		editor?.destroy();
		editor = null;
		editorHost = canvasEl;
		editor = await createFlowEditor(
			canvasEl,
			(id) => syncSelection(id),
			() => {
				if (historyLocked) return;
				recordHistory();
				if (selectedId && (selectedIsTarget || isProcessModule(selectedModuleType))) {
					incomingFields = collectIncomingFields(selectedId);
					refreshJoinFields(selectedId, selectedModuleType);
				}
			},
			(message) => showWireFlash(message),
			(k) => {
				zoomPercent = Math.round(k * 100);
			}
		);
		zoomPercent = Math.round(editor.getZoom() * 100);
	}

	function applyFlowMeta(next: Flow, preferDirty?: boolean) {
		flow = next;
		flowName = next.name;
		flowDescription = next.description ?? '';
		openFlows.open({ id: next.id, name: next.name });
		dirty =
			preferDirty ??
			getOpenFlows().tabs.find((t) => t.id === next.id)?.dirty ??
			false;
		cacheFlow(next);
		void loadWebhook();
		void loadSchedule();
	}

	async function loadFlow(id: string) {
		const seq = ++loadSeq;
		error = null;
		loadedFlowId = null;
		syncSelection(null);
		void warmFlowEditor();

		const cachedTab = getOpenFlows().tabs.find((t) => t.id === id);
		const snapshot = openFlows.peekDraft(id);
		const cached = peekCachedFlow(id);

		// Chemin rapide : cache mémoire → hydrate sans attendre l’API.
		if (cached && snapshot) {
			applyFlowMeta(cached, cachedTab?.dirty);
			busy = false;
			void (async () => {
				try {
					const remote = await apiFetch<Flow>(`/api/flows/${id}`);
					if (seq !== loadSeq) return;
					cacheFlow(remote);
					const isDirty = !!getOpenFlows().tabs.find((t) => t.id === id)?.dirty;
					if (!isDirty) {
						openFlows.stashDraft(remote.id, normalizeGraph(remote.graph));
					}
					if (flow?.id === remote.id) {
						flowName = remote.name;
						flowDescription = remote.description ?? '';
						// Mettre à jour le cache méta sans remplacer `flow` (évite de relancer l’hydrate).
						if (!isDirty && loadedFlowId === remote.id) {
							cacheFlow({ ...remote, graph: flow.graph });
						}
					}
				} catch {
					/* ignore background refresh */
				}
			})();
			return;
		}

		busy = true;
		hydrating = false;

		try {
			const remote = await Promise.race([
				apiFetch<Flow>(`/api/flows/${id}`),
				new Promise<never>((_, reject) =>
					setTimeout(() => reject(new Error('Délai de chargement dépassé.')), 20000)
				)
			]);
			if (seq !== loadSeq) return;
			applyFlowMeta(remote, cachedTab?.dirty);
			if (!snapshot) {
				openFlows.stashDraft(remote.id, normalizeGraph(remote.graph));
			}
		} catch (e) {
			if (seq !== loadSeq) return;
			error = e instanceof Error ? e.message : String(e);
			flow = null;
			openFlows.close(id);
		} finally {
			if (seq === loadSeq) busy = false;
		}
	}

	async function addModule(type: ModuleKind, at?: { x: number; y: number }) {
		await ensureEditor();
		if (!editor) return;
		const id = await editor.addNode(type, at);
		const node = editor.getNode(id);
		if (node && type === 'connection') {
			node.config = {
				...node.config,
				mode: 'read',
				operation: 'read',
				format: 'csv',
				path: '',
				connection_id: '',
				mappings: []
			};
			void editor.syncNodePorts(id);
		} else if (node && type === 'source') {
			node.config = {
				...node.config,
				operation: 'read',
				format: 'csv',
				path: '',
				connection_id: ''
			};
			editor.refreshNode(id);
		} else if (node && type === 'target') {
			node.config = {
				...node.config,
				operation: 'write',
				format: 'csv',
				path: '',
				connection_id: '',
				mappings: []
			};
			editor.refreshNode(id);
		} else if (node && type === 'filter') {
			node.config = { ...node.config, expression: '', language: 'expression' };
			editor.refreshNode(id);
		} else if (node && type === 'join') {
			node.config = {
				...node.config,
				join_type: 'inner',
				left_key: '',
				right_key: '',
				prefix_right: false,
				right_prefix: ''
			};
			editor.refreshNode(id);
		} else if (node && type === 'transform') {
			node.config = { ...node.config, variables: [], fields: [] };
			editor.refreshNode(id);
		} else if (node && type === 'script') {
			node.config = {
				...node.config,
				language: 'javascript',
				mode: 'batch',
				source: '// input: rows[] ; return rows[]\n'
			};
			editor.refreshNode(id);
		} else if (node && type === 'switch') {
			node.config = { ...node.config, field: '', cases: [] };
			void editor.syncNodePorts(id);
		} else if (node && type === 'sort') {
			node.config = { ...node.config, keys: [] };
			editor.refreshNode(id);
		} else if (node && type === 'deduplicate') {
			node.config = { ...node.config, keys: [], keep: 'first' };
			editor.refreshNode(id);
		} else if (node && type === 'aggregate') {
			node.config = { ...node.config, group_by: [], metrics: [], fields: [] };
			editor.refreshNode(id);
		} else if (node && type === 'if_else') {
			node.config = { ...node.config, expression: '' };
			editor.refreshNode(id);
		}
		editor.selectNode(id);
		syncSelection(id);
		recordHistory();
	}

	function onPaletteDragStart(e: DragEvent, type: ModuleKind) {
		e.dataTransfer?.setData('application/x-borderflow-module', type);
		if (e.dataTransfer) e.dataTransfer.effectAllowed = 'copy';
	}

	async function onCanvasDrop(e: DragEvent) {
		e.preventDefault();
		const type = e.dataTransfer?.getData('application/x-borderflow-module') ?? '';
		if (!isModuleKind(type)) return;
		await addModule(type, { x: e.clientX, y: e.clientY });
	}

	function markMetaDirty() {
		dirty = true;
		if (flow?.id) {
			openFlows.rename(flow.id, flowName.trim() || flow.name);
		}
	}

	function toggleRightPanel(panel: Exclude<RightPanel, null>) {
		if (rightCollapsed) rightCollapsed = false;
		rightPanel = rightPanel === panel ? null : panel;
	}

	function openLogsPanel() {
		rightCollapsed = false;
		rightPanel = 'logs';
	}

	function clampMaxLogs(value: number): number {
		if (!Number.isFinite(value)) return 500;
		return Math.min(5000, Math.max(50, Math.round(value)));
	}

	function logsStorageKey(flowId: string) {
		return `borderflow.flow-logs.${flowId}`;
	}

	function persistRunLogs(flowId: string, logs: RunLog[]) {
		if (typeof sessionStorage === 'undefined') return;
		try {
			sessionStorage.setItem(logsStorageKey(flowId), JSON.stringify(logs));
		} catch {
			/* quota */
		}
	}

	function restoreRunLogs(flowId: string): RunLog[] {
		if (typeof sessionStorage === 'undefined') return [];
		try {
			const raw = sessionStorage.getItem(logsStorageKey(flowId));
			if (!raw) return [];
			const parsed = JSON.parse(raw) as RunLog[];
			return Array.isArray(parsed) ? parsed : [];
		} catch {
			return [];
		}
	}

	function trimLogs(logs: RunLog[], max: number): RunLog[] {
		const limit = clampMaxLogs(max);
		return logs.length > limit ? logs.slice(logs.length - limit) : logs;
	}

	function pushLog(level: LogLevel, message: string) {
		const at = new Date().toLocaleTimeString('fr-FR', {
			hour: '2-digit',
			minute: '2-digit',
			second: '2-digit'
		});
		runLogs = trimLogs(
			[...runLogs, { id: `${Date.now()}-${runLogs.length}`, at, level, message }],
			maxArchivedLogs
		);
		if (flow) persistRunLogs(flow.id, runLogs);
	}

	function clearLogs() {
		runLogs = [];
		if (flow && typeof sessionStorage !== 'undefined') {
			sessionStorage.removeItem(logsStorageKey(flow.id));
		}
	}

	function onMaxLogsChange() {
		maxArchivedLogs = clampMaxLogs(maxArchivedLogs);
		runLogs = trimLogs(runLogs, maxArchivedLogs);
		editor?.setSettings({
			...(editor.getSettings() ?? {}),
			max_archived_logs: maxArchivedLogs
		});
		if (flow) persistRunLogs(flow.id, runLogs);
		dirty = true;
	}

	function downloadLogs() {
		if (runLogs.length === 0) return;
		const lines = runLogs.map((log) => `[${log.at}] ${log.level.toUpperCase()} ${log.message}`);
		const blob = new Blob([lines.join('\n') + '\n'], { type: 'text/plain;charset=utf-8' });
		const url = URL.createObjectURL(blob);
		const a = document.createElement('a');
		a.href = url;
		a.download = `borderflow-logs-${flow?.name?.replace(/\s+/g, '_') ?? 'flux'}-${Date.now()}.txt`;
		a.click();
		URL.revokeObjectURL(url);
	}

	function persistSelectedConfig() {
		if (!editor || !selectedId) return;
		const node = editor.getNode(selectedId);
		if (!node) return;
		const label = selectedLabel.trim() || node.label;
		const writeIo =
			isWriteOnlyNode(node.nodeType, {
				...node.config,
				mode: selectedIsTarget ? 'write' : selectedIsSource ? 'read' : node.config?.mode
			}) || selectedIsTarget;
		if (writeIo || isProcessModule(node.nodeType)) {
			incomingFields = collectIncomingFields(selectedId);
		}
		if (writeIo) pruneMappings();
		const selectedConnType = connections.find((c) => c.id === selectedConnectionId)
			?.connector_type;
		const isSql =
			selectedConnType === 'postgresql' ||
			selectedConnType === 'mysql' ||
			selectedConnType === 'sqlite' ||
			selectedConnType === 'sqlserver' ||
			selectedConnType === 'azure_sql' ||
			selectedConnType === 'duckdb' ||
			selectedConnType === 'oracle' ||
			selectedConnType === 'snowflake' ||
			selectedConnType === 'bigquery' ||
			selectedConnType === 'redshift' ||
			selectedConnType === 'databricks' ||
			selectedConnType === 'athena';
		const isMongo = selectedConnType === 'mongodb';
		const isRedis = selectedConnType === 'redis';
		const isElastic =
			selectedConnType === 'elasticsearch' || selectedConnType === 'opensearch';
		const isHttp = selectedConnType === 'http';
		const isGraphql = selectedConnType === 'graphql';
		const isKafka = selectedConnType === 'kafka';
		const isRabbit = selectedConnType === 'rabbitmq';
		const isCassandra = selectedConnType === 'cassandra';
		const isNeo4j = selectedConnType === 'neo4j';
		const isSaasCrm =
			selectedConnType === 'salesforce' ||
			selectedConnType === 'hubspot' ||
			selectedConnType === 'slack' ||
			selectedConnType === 'dynamodb' ||
			selectedConnType === 'gremlin' ||
			selectedConnType === 'imap' ||
			selectedConnType === 'smtp';
		const isStructured =
			isSql ||
			isMongo ||
			isRedis ||
			isElastic ||
			isHttp ||
			isGraphql ||
			isKafka ||
			isRabbit ||
			isCassandra ||
			isNeo4j ||
			isSaasCrm;
		const limitNum = Number(selectedLimit);
		const fieldsPayload = schemaFields.map((f) => ({ name: f.name, type: f.type }));
		const ioConfig = isSql
			? {
					connection_id: selectedConnectionId,
					table: selectedTable.trim() || undefined,
					query:
						selectedIsSource && selectedQuery.trim()
							? selectedQuery.trim()
							: undefined,
					limit:
						selectedIsSource && Number.isFinite(limitNum) && limitNum > 0
							? limitNum
							: undefined,
					truncate: selectedIsTarget ? selectedTruncate : undefined,
					mode: selectedConnectorMode.trim() || undefined,
					s3_path: selectedS3Path.trim() || undefined,
					iam_role: selectedIamRole.trim() || undefined,
					fields: fieldsPayload
				}
			: isMongo
				? {
						connection_id: selectedConnectionId,
						database: selectedMongoDatabase.trim() || undefined,
						collection: selectedCollection.trim() || undefined,
						filter:
							selectedIsSource && selectedFilter.trim()
								? selectedFilter.trim()
								: undefined,
						limit:
							selectedIsSource && Number.isFinite(limitNum) && limitNum > 0
								? limitNum
								: undefined,
						fields: fieldsPayload
					}
				: isRedis
					? {
							connection_id: selectedConnectionId,
							redis_operation: selectedRedisOperation,
							key: selectedRedisKey.trim() || undefined,
							pattern:
								selectedRedisOperation === 'keys'
									? selectedRedisPattern.trim() || '*'
									: undefined,
							fields: fieldsPayload
						}
					: isElastic
						? {
								connection_id: selectedConnectionId,
								index: selectedEsIndex.trim() || undefined,
								query:
									selectedIsSource && selectedQuery.trim()
										? selectedQuery.trim()
										: undefined,
								limit:
									selectedIsSource && Number.isFinite(limitNum) && limitNum > 0
										? limitNum
										: undefined,
								truncate: selectedIsTarget ? selectedTruncate : undefined,
								fields: fieldsPayload
							}
						: isHttp
							? {
									connection_id: selectedConnectionId,
									path: selectedPath.trim(),
									method: selectedIsTarget
										? selectedHttpMethod.trim() || 'POST'
										: 'GET',
									items_path:
										selectedIsSource && selectedItemsPath.trim()
											? selectedItemsPath.trim()
											: undefined,
									limit:
										selectedIsSource &&
										Number.isFinite(limitNum) &&
										limitNum > 0
											? limitNum
											: undefined,
									pagination:
										selectedIsSource && selectedPaginationMode !== 'none'
											? {
													mode: selectedPaginationMode,
													page_param: selectedPageParam.trim() || undefined,
													cursor_path: selectedCursorPath.trim() || undefined,
													max_pages: Number(selectedMaxPages) || 10
												}
											: undefined,
									fields: fieldsPayload
								}
							: isGraphql
								? {
										connection_id: selectedConnectionId,
										query: selectedQuery.trim() || undefined,
										variables:
											selectedIsSource && selectedFilter.trim()
												? selectedFilter.trim()
												: undefined,
										mode:
											selectedIsSource && selectedGraphqlSubscription
												? 'subscription'
												: undefined,
										items_path:
											selectedIsSource && selectedItemsPath.trim()
												? selectedItemsPath.trim()
												: undefined,
										limit:
											selectedIsSource &&
											Number.isFinite(limitNum) &&
											limitNum > 0
												? limitNum
												: undefined,
										fields: fieldsPayload
									}
								: isKafka || isRabbit
									? {
											connection_id: selectedConnectionId,
											topic: isKafka
												? selectedTable.trim() || undefined
												: undefined,
											queue: isRabbit
												? selectedTable.trim() || undefined
												: undefined,
											table: selectedTable.trim() || undefined,
											limit:
												selectedIsSource &&
												Number.isFinite(limitNum) &&
												limitNum > 0
													? limitNum
													: undefined,
											eos_mode:
												isKafka && selectedEosMode !== 'none'
													? selectedEosMode
													: undefined,
											fields: fieldsPayload
										}
									: isSaasCrm
										? selectedConnType === 'imap'
											? {
													connection_id: selectedConnectionId,
													limit:
														selectedIsSource &&
														Number.isFinite(limitNum) &&
														limitNum > 0
															? limitNum
															: undefined,
													fields: fieldsPayload
												}
											: selectedConnType === 'smtp'
												? {
														connection_id: selectedConnectionId,
														from: selectedPath.trim() || undefined,
														to: selectedTable.trim() || undefined,
														subject: selectedQuery.trim() || undefined,
														fields: fieldsPayload
													}
												: {
														connection_id: selectedConnectionId,
														table: selectedTable.trim() || undefined,
														object: selectedTable.trim() || undefined,
														channel: selectedTable.trim() || undefined,
														query:
															selectedIsSource && selectedQuery.trim()
																? selectedQuery.trim()
																: undefined,
														mode: selectedConnectorMode.trim() || undefined,
														limit:
															selectedIsSource &&
															Number.isFinite(limitNum) &&
															limitNum > 0
																? limitNum
																: undefined,
														fields: fieldsPayload
													}
									: isCassandra
										? {
												connection_id: selectedConnectionId,
												table: selectedTable.trim() || undefined,
												query:
													selectedIsSource && selectedQuery.trim()
														? selectedQuery.trim()
														: undefined,
												limit:
													selectedIsSource &&
													Number.isFinite(limitNum) &&
													limitNum > 0
														? limitNum
														: undefined,
												fields: fieldsPayload
											}
										: isNeo4j
											? {
													connection_id: selectedConnectionId,
													query: selectedQuery.trim() || undefined,
													limit:
														selectedIsSource &&
														Number.isFinite(limitNum) &&
														limitNum > 0
															? limitNum
															: undefined,
													fields: fieldsPayload
												}
							: {
									connection_id: selectedConnectionId,
									path: selectedPath.trim(),
									format: selectedFormat,
									separators:
										selectedFormat === 'raw' || selectedFormat === 'csv'
											? [...selectedSeparators]
											: undefined,
									sheet: formatNeedsSheet(selectedFormat)
										? selectedSheets[0]?.trim() ||
											selectedSheet.trim() ||
											undefined
										: undefined,
									sheets:
										formatNeedsSheet(selectedFormat) &&
										selectedSheets.length > 0
											? [...selectedSheets]
											: undefined,
									xml_row_tag:
										selectedFormat === 'xml'
											? selectedXmlRowTag.trim() || 'row'
											: undefined,
									fixed_widths:
										selectedFormat === 'fixed' && selectedFixedWidths.trim()
											? selectedFixedWidths
													.split(/[,;\s]+/)
													.map((s) => Number(s.trim()))
													.filter((n) => Number.isFinite(n) && n > 0)
											: undefined,
									html_table_index:
										selectedFormat === 'html'
											? Number(selectedHtmlTableIndex) || 0
											: undefined,
									fields: fieldsPayload
								};
		const processConfig = buildProcessConfig(node.nodeType);
		const connMode: ConnectionMode = selectedIsTarget ? 'write' : 'read';
		const prev = { ...(node.config ?? {}) } as Record<string, unknown>;
		if (isStructured) {
			if (!isHttp) delete prev.path;
			delete prev.format;
			delete prev.separators;
			delete prev.sheet;
			delete prev.sheets;
			delete prev.xml_row_tag;
			delete prev.fixed_widths;
			delete prev.html_table_index;
		}
		if (!isSql && !isKafka && !isRabbit && !isCassandra) {
			delete prev.table;
		}
		if (!isSql && !isElastic && !isGraphql && !isCassandra && !isNeo4j) {
			delete prev.query;
		}
		if (!isSql && !isElastic) {
			delete prev.truncate;
		}
		if (!isMongo) {
			delete prev.database;
			delete prev.collection;
		}
		if (!isGraphql) {
			delete prev.variables;
		}
		if (!isMongo && !isGraphql) {
			delete prev.filter;
		}
		if (!isRedis) {
			delete prev.redis_operation;
			delete prev.key;
			delete prev.pattern;
		}
		if (!isElastic) {
			delete prev.index;
		}
		if (!isKafka) {
			delete prev.topic;
		}
		if (!isRabbit) {
			delete prev.queue;
		}
		if (!isHttp) {
			delete prev.method;
		}
		if (!isHttp && !isGraphql) {
			delete prev.items_path;
		}
		if (!isStructured) {
			delete prev.limit;
		}
		node.config = cloneConfig({
			...prev,
			label,
			...(node.nodeType === 'connection'
				? {
						...ioConfig,
						mode: connMode,
						operation: connMode,
						...(connMode === 'write'
							? {
									mappings: fieldMappings.map((m) => ({
										source: m.source,
										target: m.target
									}))
								}
							: {})
					}
				: node.nodeType === 'source'
					? { ...ioConfig, operation: 'read' }
					: node.nodeType === 'target'
						? {
								...ioConfig,
								operation: 'write',
								mappings: fieldMappings.map((m) => ({
									source: m.source,
									target: m.target
								}))
							}
						: isProcessModule(node.nodeType)
							? processConfig
							: {})
		});
		node.label = label;
		if (
			node.nodeType === 'switch' ||
			node.nodeType === 'connection' ||
			node.nodeType === 'source'
		) {
			void editor.syncNodePorts(selectedId).then(() => {
				editor?.refreshNode(selectedId!);
				recordHistory();
			});
		} else {
			editor.refreshNode(selectedId);
			recordHistory();
		}
	}

	function sheetOptsForFormat(format: string): Record<string, unknown> {
		if (!formatNeedsSheet(format)) return {};
		return {
			sheet: selectedSheets[0]?.trim() || selectedSheet.trim() || undefined
		};
	}

	async function openSheetPicker() {
		if (!$environment || !selectedConnectionId || !selectedPath.trim()) {
			sheetPickerError = 'Choisissez un connecteur et un fichier.';
			sheetPickerSheets = [];
			sheetPickerOpen = true;
			return;
		}
		sheetPickerOpen = true;
		sheetPickerBusy = true;
		sheetPickerError = null;
		sheetPickerSheets = [];
		try {
			const result = await apiFetch<{ sheets: string[] }>(
				`/api/environments/${$environment.id}/connections/${selectedConnectionId}/sheets`,
				{
					method: 'POST',
					body: JSON.stringify({ path: selectedPath.trim() })
				}
			);
			sheetPickerSheets = Array.isArray(result.sheets) ? result.sheets : [];
			if (sheetPickerSheets.length === 0) {
				sheetPickerError = 'Aucune feuille dans ce fichier.';
			}
		} catch (e) {
			sheetPickerError = e instanceof Error ? e.message : String(e);
		} finally {
			sheetPickerBusy = false;
		}
	}

	function applySheetSelection(picked: string[]) {
		const names = normalizeSheetNames(picked);
		if (names.length === 0) {
			sheetPickerOpen = false;
			return;
		}
		selectedSheets = names;
		selectedSheet = names[0] ?? '';
		const fromPath = formatFromSpreadsheetPath(selectedPath);
		if (fromPath && selectedFormat !== fromPath) selectedFormat = fromPath;
		else if (!formatNeedsSheet(selectedFormat)) selectedFormat = fromPath ?? 'xlsx';
		sheetPickerOpen = false;
		persistSelectedConfig();
	}

	function onIoFormatChange() {
		if (formatNeedsSheet(selectedFormat) && selectedPath.trim() && selectedIsSource) {
			void openSheetPicker();
		}
	}

	function normalizeIncomingMode(raw: unknown): IncomingMode {
		const v = String(raw ?? 'all');
		if (v === 'include' || v === 'exclude') return v;
		return 'all';
	}

	function incomingConfig(): Record<string, unknown> {
		return {
			incoming_mode: incomingMode,
			incoming_fields: incomingMode === 'all' ? [] : [...incomingSelection]
		};
	}

	function toggleIncomingField(field: string) {
		if (incomingSelection.includes(field)) {
			incomingSelection = incomingSelection.filter((f) => f !== field);
		} else {
			incomingSelection = [...incomingSelection, field];
		}
		persistSelectedConfig();
	}

	function defaultJoinPrefix(): string {
		if (!editor || !selectedId) return 'right';
		const edge = editor
			.getConnections()
			.find((c) => c.target === selectedId && c.targetInput === 'right');
		const right = edge ? editor.getNode(edge.source) : undefined;
		const label = String(right?.config?.label ?? right?.label ?? 'right')
			.trim()
			.replace(/\s+/g, '_');
		return label || 'right';
	}

	function buildProcessConfig(type: ModuleKind): Record<string, unknown> {
		const incoming = incomingConfig();
		switch (type) {
			case 'filter':
				return {
					...incoming,
					expression: filterExpression,
					language: filterLanguage || 'expression'
				};
			case 'if_else':
				return { ...incoming, expression: ifExpression };
			case 'switch':
				return {
					...incoming,
					field: switchField,
					cases: switchCases.map((c) => ({ value: c.value.trim() })).filter((c) => c.value)
				};
			case 'transform':
				return {
					...incoming,
					variables: transformVars.map((v) => ({
						name: v.name.trim(),
						expression: v.expression
					})),
					fields: [
						...incomingFields.map((f) => ({ name: f.name, type: f.type })),
						...transformVars
							.filter((v) => v.name.trim())
							.map((v) => ({ name: v.name.trim(), type: 'string' as FieldType }))
					]
				};
			case 'join': {
				let prefix = joinRightPrefix.trim().replace(/_+$/, '');
				if (joinPrefixRight && !prefix) {
					prefix = defaultJoinPrefix().replace(/_+$/, '');
					joinRightPrefix = prefix;
				}
				return {
					join_type: joinType,
					left_key: joinLeftKey.trim(),
					right_key: joinRightKey.trim(),
					prefix_right: joinPrefixRight,
					right_prefix: joinPrefixRight ? prefix : '',
					fields: [
						...joinLeftFields.map((f) => ({ name: f.name, type: f.type })),
						...joinRightFields.map((f) => {
							const name = joinPrefixRight ? `${prefix}_${f.name}` : f.name;
							return { name, type: f.type };
						})
					]
				};
			}
			case 'script':
				return {
					...incoming,
					language: scriptLanguage || 'javascript',
					source: scriptSource,
					mode: scriptMode
				};
			case 'sort':
				return {
					...incoming,
					keys: sortKeys
						.map((k) => ({ field: k.field.trim(), dir: k.dir }))
						.filter((k) => k.field)
				};
			case 'deduplicate':
				return { ...incoming, keys: [...dedupeKeys], keep: dedupeKeep };
			case 'aggregate': {
				const metrics = aggMetrics
					.map((m) => ({
						fn: m.fn,
						field: m.field.trim(),
						as: m.as.trim() || `${m.fn}_${m.field.trim()}`
					}))
					.filter((m) => m.fn === 'count' || m.field);
				return {
					...incoming,
					group_by: [...aggGroupBy],
					metrics,
					fields: [
						...aggGroupBy.map((name) => ({ name, type: 'string' as FieldType })),
						...metrics.map((m) => ({ name: m.as, type: 'number' as FieldType }))
					]
				};
			}
			default:
				return { ...incoming };
		}
	}

	$effect(() => {
		const tab = processPopupTab;
		const id = selectedId;
		const kind = selectedModuleType;
		if (!id || !isProcessModule(kind)) return;
		void tab;
		if (!editor) return;
		untrack(() => {
			incomingFields = collectIncomingFields(id);
			refreshJoinFields(id, kind);
		});
	});

	$effect(() => {
		if (selectedModuleType !== 'join') return;
		if (!joinPrefixRight) return;
		if (joinRightPrefix.trim()) return;
		const prefix = untrack(() => defaultJoinPrefix());
		joinRightPrefix = prefix;
	});

	function appendToFilter(token: string) {
		filterExpression = filterExpression ? `${filterExpression}${token}` : token;
		persistSelectedConfig();
	}

	function appendToIfExpr(token: string) {
		ifExpression = ifExpression ? `${ifExpression}${token}` : token;
		persistSelectedConfig();
	}

	function addSwitchCase() {
		switchCases = [...switchCases, { value: '' }];
	}

	function updateSwitchCase(index: number, value: string) {
		switchCases = switchCases.map((c, i) => (i === index ? { value } : c));
	}

	function removeSwitchCase(index: number) {
		switchCases = switchCases.filter((_, i) => i !== index);
		persistSelectedConfig();
	}

	function addTransformVar() {
		transformVars = [...transformVars, { name: '', expression: '' }];
	}

	function updateTransformVar(
		index: number,
		patch: Partial<TransformVar>
	) {
		transformVars = transformVars.map((v, i) => (i === index ? { ...v, ...patch } : v));
	}

	function addSortKey() {
		sortKeys = [...sortKeys, { field: '', dir: 'asc' }];
	}

	function updateSortKey(index: number, patch: Partial<SortKey>) {
		sortKeys = sortKeys.map((k, i) => (i === index ? { ...k, ...patch } : k));
		persistSelectedConfig();
	}

	function removeSortKey(index: number) {
		sortKeys = sortKeys.filter((_, i) => i !== index);
		persistSelectedConfig();
	}

	function toggleDedupeKey(field: string) {
		dedupeKeys = dedupeKeys.includes(field)
			? dedupeKeys.filter((k) => k !== field)
			: [...dedupeKeys, field];
		persistSelectedConfig();
	}

	function toggleGroupBy(field: string) {
		aggGroupBy = aggGroupBy.includes(field)
			? aggGroupBy.filter((k) => k !== field)
			: [...aggGroupBy, field];
		persistSelectedConfig();
	}

	function addAggMetric() {
		aggMetrics = [...aggMetrics, { fn: 'count', field: '', as: '' }];
	}

	function updateAggMetric(index: number, patch: Partial<AggMetric>) {
		aggMetrics = aggMetrics.map((m, i) => (i === index ? { ...m, ...patch } : m));
		persistSelectedConfig();
	}

	function removeAggMetric(index: number) {
		aggMetrics = aggMetrics.filter((_, i) => i !== index);
		persistSelectedConfig();
	}

	function removeTransformVar(index: number) {
		transformVars = transformVars.filter((_, i) => i !== index);
		persistSelectedConfig();
	}

	function insertIntoTransformExpr(index: number, token: string) {
		const current = transformVars[index];
		if (!current) return;
		updateTransformVar(index, {
			expression: current.expression ? `${current.expression}${token}` : token
		});
		persistSelectedConfig();
	}

	function selectedConnType(): string | undefined {
		return connections.find((c) => c.id === selectedConnectionId)?.connector_type;
	}

	function isSqlConn(t: string | undefined): boolean {
		return (
			t === 'postgresql' ||
			t === 'mysql' ||
			t === 'sqlite' ||
			t === 'sqlserver' ||
			t === 'azure_sql' ||
			t === 'duckdb' ||
			t === 'oracle' ||
			t === 'snowflake' ||
			t === 'bigquery' ||
			t === 'redshift' ||
			t === 'databricks' ||
			t === 'athena'
		);
	}

	function structuredReadBody(): Record<string, unknown> | null {
		const t = selectedConnType();
		const limitNum = Number(selectedLimit);
		const limit = Number.isFinite(limitNum) && limitNum > 0 ? limitNum : undefined;
		if (isSqlConn(t)) {
			return {
				table: selectedTable.trim() || undefined,
				query: selectedQuery.trim() || undefined,
				limit
			};
		}
		if (t === 'mongodb') {
			return {
				database: selectedMongoDatabase.trim() || undefined,
				collection: selectedCollection.trim() || undefined,
				filter: selectedFilter.trim() || undefined,
				limit
			};
		}
		if (t === 'redis') {
			return {
				redis_operation: selectedRedisOperation,
				key: selectedRedisKey.trim() || undefined,
				pattern: selectedRedisPattern.trim() || undefined
			};
		}
		if (t === 'elasticsearch' || t === 'opensearch') {
			return {
				index: selectedEsIndex.trim() || undefined,
				query: selectedQuery.trim() || undefined,
				limit
			};
		}
		if (t === 'http') {
			return {
				path: selectedPath.trim() || undefined,
				items_path: selectedItemsPath.trim() || undefined,
				limit
			};
		}
		if (t === 'graphql') {
			return {
				query: selectedQuery.trim() || undefined,
				variables: selectedFilter.trim() || undefined,
				items_path: selectedItemsPath.trim() || undefined,
				mode: selectedGraphqlSubscription ? 'subscription' : undefined,
				limit
			};
		}
		if (t === 'kafka') {
			return {
				topic: selectedTable.trim() || undefined,
				max_messages: limit,
				limit
			};
		}
		if (t === 'rabbitmq') {
			return {
				queue: selectedTable.trim() || undefined,
				max_messages: limit,
				limit
			};
		}
		if (t === 'cassandra') {
			return {
				table: selectedTable.trim() || undefined,
				query: selectedQuery.trim() || undefined,
				limit
			};
		}
		if (t === 'neo4j') {
			return {
				query: selectedQuery.trim() || undefined,
				limit
			};
		}
		if (t === 'imap') {
			return { limit };
		}
		return null;
	}

	function canLoadStructuredSchema(t: string | undefined): boolean {
		if (isSqlConn(t)) return !!(selectedTable.trim() || selectedQuery.trim());
		if (t === 'mongodb') return !!selectedCollection.trim();
		if (t === 'redis') {
			return selectedRedisOperation === 'keys' || !!selectedRedisKey.trim();
		}
		if (t === 'elasticsearch' || t === 'opensearch') return !!selectedEsIndex.trim();
		if (t === 'http') return !!selectedPath.trim();
		if (t === 'graphql' || t === 'neo4j') return !!selectedQuery.trim();
		if (t === 'kafka' || t === 'rabbitmq') return !!selectedTable.trim();
		if (t === 'cassandra') return !!(selectedTable.trim() || selectedQuery.trim());
		if (t === 'imap') return true;
		if (t === 'smtp') return !!(selectedPath.trim() && selectedTable.trim());
		return false;
	}

	function namesFromGraphqlIntrospectPreview(preview: unknown): string[] {
		const rows = (preview as { rows?: unknown[] })?.rows;
		if (!Array.isArray(rows) || rows.length < 2 || !Array.isArray(rows[0])) return [];
		const hdr = (rows[0] as unknown[]).map((c) => String(c));
		const typeI = hdr.indexOf('type');
		const fieldI = hdr.indexOf('field');
		if (fieldI < 0) return [];
		const names: string[] = [];
		for (let i = 1; i < rows.length; i++) {
			const row = rows[i];
			if (!Array.isArray(row)) continue;
			const type = typeI >= 0 ? String(row[typeI] ?? '').trim() : '';
			const field = String(row[fieldI] ?? '').trim();
			if (!field) continue;
			names.push(type ? `${type}.${field}` : field);
		}
		return [...new Set(names)];
	}

	async function graphqlIntrospect() {
		if (!$environment || !selectedConnectionId) {
			fieldsError = 'Choisissez un connecteur GraphQL.';
			return;
		}
		if (selectedConnType() !== 'graphql') return;
		fieldsBusy = true;
		fieldsError = null;
		try {
			const result = await apiFetch<ConnectionReadResult>(
				`/api/environments/${$environment.id}/connections/${selectedConnectionId}/read`,
				{
					method: 'POST',
					body: JSON.stringify({
						operation: 'introspect',
						query: '__introspect__'
					})
				}
			);
			if (!result.ok) {
				schemaFields = [];
				fieldsError = result.message;
				return;
			}
			const names = namesFromGraphqlIntrospectPreview(result.preview);
			schemaFields = mergeFieldTypes(names, schemaFields);
			if (schemaFields.length === 0) {
				fieldsError = 'Introspection : aucun champ détecté.';
			}
			persistSelectedConfig();
		} catch (e) {
			schemaFields = [];
			fieldsError = e instanceof Error ? e.message : String(e);
		} finally {
			fieldsBusy = false;
		}
	}

	async function loadSchemaFields() {
		const t = selectedConnType();
		const structured = structuredReadBody();
		if (
			!$environment ||
			!selectedConnectionId ||
			(structured ? !canLoadStructuredSchema(t) : !selectedPath.trim())
		) {
			schemaFields = [];
			fieldsError = structured
				? 'Choisissez un connecteur et les paramètres de lecture.'
				: 'Choisissez un connecteur et un fichier.';
			return;
		}
		fieldsBusy = true;
		fieldsError = null;
		try {
			const format = selectedFormat;
			const result = await apiFetch<ConnectionReadResult>(
				`/api/environments/${$environment.id}/connections/${selectedConnectionId}/read`,
				{
					method: 'POST',
					body: JSON.stringify(
						structured ?? {
							path: selectedPath.trim(),
							format,
							...sheetOptsForFormat(format),
							xml_row_tag:
								format === 'xml' ? selectedXmlRowTag.trim() || 'row' : undefined,
							fixed_widths:
								format === 'fixed' && selectedFixedWidths.trim()
									? selectedFixedWidths
											.split(/[,;\s]+/)
											.map((s) => Number(s.trim()))
											.filter((n) => Number.isFinite(n) && n > 0)
									: undefined,
							html_table_index:
								format === 'html' ? Number(selectedHtmlTableIndex) || 0 : undefined
						}
					)
				}
			);
			if (!result.ok) {
				schemaFields = [];
				fieldsError = result.message;
				return;
			}
			const names = extractNamesFromPreview(
				result.preview,
				structured ? 'json' : format,
				selectedSeparators
			);
			schemaFields = mergeFieldTypes(names, schemaFields);
			if (schemaFields.length === 0) {
				fieldsError = 'Aucun champ détecté dans l’en-tête.';
			}
			persistSelectedConfig();
		} catch (e) {
			schemaFields = [];
			fieldsError = e instanceof Error ? e.message : String(e);
		} finally {
			fieldsBusy = false;
		}
	}

	function formatPreview(preview: unknown): string {
		if (preview == null) return '';
		if (typeof preview === 'string') return preview;
		return JSON.stringify(preview, null, 2);
	}

	function sepChar(sep: SepKey): string {
		return SEP_OPTIONS.find((s) => s.value === sep)?.char ?? ',';
	}

	function parseRowsFromPreview(
		preview: unknown,
		format: string,
		seps: SepKey[]
	): string[][] {
		if (format === 'csv' || format === 'json' || format === 'jsonl') {
			const rows = (preview as { rows?: unknown })?.rows;
			if (Array.isArray(rows)) {
				return rows
					.filter((r) => Array.isArray(r))
					.map((r) => (r as unknown[]).map((c) => String(c)));
			}
		}
		const raw =
			preview && typeof preview === 'object' && 'raw' in (preview as object)
				? String((preview as { raw: unknown }).raw ?? '')
				: '';
		if (!raw.trim()) return [];
		if (format === 'json') {
			try {
				const parsed = JSON.parse(raw);
				const arr = Array.isArray(parsed) ? parsed : [parsed];
				const keys = Array.from(
					new Set(
						arr.flatMap((o) =>
							o && typeof o === 'object' ? Object.keys(o as object) : []
						)
					)
				);
				return [
					keys,
					...arr.map((o) =>
						keys.map((k) =>
							o && typeof o === 'object'
								? String((o as Record<string, unknown>)[k] ?? '')
								: ''
						)
					)
				];
			} catch {
				return [];
			}
		}
		if (format === 'jsonl') {
			const lines = raw.split(/\r?\n/).filter((l) => l.trim());
			const objs: Record<string, unknown>[] = [];
			for (const line of lines) {
				try {
					const o = JSON.parse(line);
					if (o && typeof o === 'object') objs.push(o as Record<string, unknown>);
				} catch {
					return [];
				}
			}
			const keys = Array.from(new Set(objs.flatMap((o) => Object.keys(o))));
			return [keys, ...objs.map((o) => keys.map((k) => String(o[k] ?? '')))];
		}
		const col = sepChar(seps.find((s) => s !== 'newline') ?? 'comma');
		const useNl = seps.includes('newline');
		const lines = useNl ? raw.split(/\r?\n/).filter((l) => l.trim()) : [raw];
		return lines.map((line) => line.split(col).map((c) => c.trim()));
	}

	async function runModuleTest() {
		if (!$environment) {
			testError = 'Environnement indisponible.';
			return;
		}
		if (!editor || !selectedId) {
			testError = 'Aucun module sélectionné.';
			return;
		}
		testBusy = true;
		testError = null;
		testPreview = null;
		testTable = null;
		try {
			persistSelectedConfig();
			if (selectedIsSource) {
				const structured = structuredReadBody();
				const t = selectedConnType();
				if (
					!selectedConnectionId ||
					(structured ? !canLoadStructuredSchema(t) : !selectedPath.trim())
				) {
					testError = structured
						? 'Choisissez un connecteur et les paramètres (onglet Connexion).'
						: 'Choisissez un connecteur et un chemin (onglet Connexion).';
					return;
				}
				const format = selectedFormat;
				const result = await apiFetch<ConnectionReadResult>(
					`/api/environments/${$environment.id}/connections/${selectedConnectionId}/read`,
					{
						method: 'POST',
						body: JSON.stringify(
							structured ?? {
								path: selectedPath.trim(),
								format,
								...sheetOptsForFormat(format),
								xml_row_tag:
									format === 'xml'
										? selectedXmlRowTag.trim() || 'row'
										: undefined,
								fixed_widths:
									format === 'fixed' && selectedFixedWidths.trim()
										? selectedFixedWidths
												.split(/[,;\s]+/)
												.map((s) => Number(s.trim()))
												.filter((n) => Number.isFinite(n) && n > 0)
										: undefined,
								html_table_index:
									format === 'html'
										? Number(selectedHtmlTableIndex) || 0
										: undefined
							}
						)
					}
				);
				if (!result.ok) {
					testError = result.message;
					return;
				}
				const rows = parseRowsFromPreview(
					result.preview,
					structured ? 'json' : format,
					selectedSeparators
				);
				const fields = rows[0] ?? [];
				const body = rows.slice(1, 1 + previewLimit);
				testTable =
					fields.length > 0
						? { fields, rows: body.map((r) => fields.map((_, i) => r[i] ?? '')) }
						: null;
				testPreview = `${result.message}\n${formatPreview(result.preview)}`;
				return;
			}

			if (selectedIsTarget) {
				if (!selectedId) return;
				incomingFields = collectIncomingFields(selectedId);
				const edge = editor.getConnections().find((c) => c.target === selectedId);
				if (!edge) {
					testError = 'Reliez une source pour tester le mapping.';
					return;
				}
				const source = editor.getNode(edge.source);
				const srcConn = String(source?.config?.connection_id ?? '');
				const srcPath = String(source?.config?.path ?? '');
				const srcFormat = String(source?.config?.format ?? 'csv');
				const srcSeps = normalizeSeparators(source?.config?.separators);
				const srcConnType = connections.find((c) => c.id === srcConn)?.connector_type;
				const srcCfg = source?.config ?? {};
				const srcStructuredBody = (): Record<string, unknown> | null => {
					if (
						srcConnType === 'postgresql' ||
						srcConnType === 'mysql' ||
						srcConnType === 'sqlite' ||
						srcConnType === 'sqlserver' ||
						srcConnType === 'duckdb' ||
						srcConnType === 'oracle' ||
						srcConnType === 'snowflake' ||
						srcConnType === 'bigquery'
					) {
						return {
							table: String(srcCfg.table ?? '').trim() || undefined,
							query: String(srcCfg.query ?? '').trim() || undefined,
							limit: srcCfg.limit != null ? Number(srcCfg.limit) : undefined
						};
					}
					if (srcConnType === 'mongodb') {
						return {
							database: String(srcCfg.database ?? '').trim() || undefined,
							collection: String(srcCfg.collection ?? '').trim() || undefined,
							filter: String(srcCfg.filter ?? '').trim() || undefined,
							limit: srcCfg.limit != null ? Number(srcCfg.limit) : undefined
						};
					}
					if (srcConnType === 'redis') {
						return {
							redis_operation: String(srcCfg.redis_operation ?? 'keys'),
							key: String(srcCfg.key ?? '').trim() || undefined,
							pattern: String(srcCfg.pattern ?? '*').trim() || undefined
						};
					}
					if (srcConnType === 'elasticsearch' || srcConnType === 'opensearch') {
						return {
							index: String(srcCfg.index ?? '').trim() || undefined,
							query: String(srcCfg.query ?? '').trim() || undefined,
							limit: srcCfg.limit != null ? Number(srcCfg.limit) : undefined
						};
					}
					if (srcConnType === 'http') {
						return {
							path: String(srcCfg.path ?? '').trim() || undefined,
							items_path: String(srcCfg.items_path ?? '').trim() || undefined,
							limit: srcCfg.limit != null ? Number(srcCfg.limit) : undefined
						};
					}
					if (srcConnType === 'graphql') {
						return {
							query: String(srcCfg.query ?? '').trim() || undefined,
							variables: String(srcCfg.variables ?? srcCfg.filter ?? '').trim() || undefined,
							items_path: String(srcCfg.items_path ?? '').trim() || undefined,
							mode:
								String(srcCfg.mode ?? '').toLowerCase() === 'subscription'
									? 'subscription'
									: undefined,
							limit: srcCfg.limit != null ? Number(srcCfg.limit) : undefined
						};
					}
					if (srcConnType === 'kafka') {
						return {
							topic: String(srcCfg.topic ?? srcCfg.table ?? '').trim() || undefined,
							limit: srcCfg.limit != null ? Number(srcCfg.limit) : undefined
						};
					}
					if (srcConnType === 'rabbitmq') {
						return {
							queue: String(srcCfg.queue ?? srcCfg.table ?? '').trim() || undefined,
							limit: srcCfg.limit != null ? Number(srcCfg.limit) : undefined
						};
					}
					if (srcConnType === 'cassandra') {
						return {
							table: String(srcCfg.table ?? '').trim() || undefined,
							query: String(srcCfg.query ?? '').trim() || undefined,
							limit: srcCfg.limit != null ? Number(srcCfg.limit) : undefined
						};
					}
					if (srcConnType === 'neo4j') {
						return {
							query: String(srcCfg.query ?? '').trim() || undefined,
							limit: srcCfg.limit != null ? Number(srcCfg.limit) : undefined
						};
					}
					return null;
				};
				const srcBody = srcStructuredBody();
				const srcOk =
					srcConn &&
					(srcBody
						? srcConnType === 'postgresql' ||
							srcConnType === 'mysql' ||
							srcConnType === 'sqlite' ||
							srcConnType === 'sqlserver' ||
							srcConnType === 'duckdb' ||
							srcConnType === 'oracle' ||
							srcConnType === 'snowflake' ||
							srcConnType === 'bigquery'
							? !!(srcBody.table || srcBody.query)
							: srcConnType === 'mongodb'
								? !!srcBody.collection
								: srcConnType === 'redis'
									? true
									: srcConnType === 'elasticsearch' ||
										  srcConnType === 'opensearch'
										? !!srcBody.index
										: srcConnType === 'http'
											? !!srcBody.path
											: srcConnType === 'graphql' || srcConnType === 'neo4j'
												? !!srcBody.query
												: srcConnType === 'kafka'
													? !!srcBody.topic
													: srcConnType === 'rabbitmq'
														? !!srcBody.queue
														: srcConnType === 'cassandra'
															? !!(srcBody.table || srcBody.query)
															: false
						: !!srcPath);
				if (!srcOk) {
					testError = srcBody
						? 'La source reliée n’a pas de paramètres de lecture.'
						: 'La source reliée n’a pas de connexion/chemin.';
					return;
				}
				if (fieldMappings.length === 0) {
					testError = 'Aucune assignation à tester.';
					return;
				}
				const result = await apiFetch<ConnectionReadResult>(
					`/api/environments/${$environment.id}/connections/${srcConn}/read`,
					{
						method: 'POST',
						body: JSON.stringify(
							srcBody ?? {
								path: srcPath,
								format: srcFormat,
								sheet: formatNeedsSheet(srcFormat)
									? String(srcCfg.sheet ?? '').trim() || undefined
									: undefined,
								xml_row_tag:
									srcFormat === 'xml'
										? String(srcCfg.xml_row_tag ?? 'row').trim() || 'row'
										: undefined,
								fixed_widths: srcCfg.fixed_widths,
								html_table_index: srcCfg.html_table_index
							}
						)
					}
				);
				if (!result.ok) {
					testError = result.message;
					return;
				}
				const rows = parseRowsFromPreview(
					result.preview,
					srcBody ? 'json' : srcFormat,
					srcSeps
				);
				if (rows.length === 0) {
					testError = 'Aucune donnée lue depuis la source.';
					return;
				}
				const header = rows[0] ?? [];
				const outHeaders =
					schemaFields.length > 0
						? schemaFields.map((f) => f.name)
						: fieldMappings.map((m) => m.target);
				const mappedRows = rows.slice(1, 21).map((row) =>
					outHeaders.map((targetName) => {
						const map = fieldMappings.find((m) => m.target === targetName);
						if (!map) return '';
						const idx = header.indexOf(map.source);
						return idx >= 0 ? (row[idx] ?? '') : '';
					})
				);
				testTable = outHeaders.length
					? { fields: outHeaders, rows: mappedRows.slice(0, previewLimit) }
					: null;
				testPreview = formatPreview({
					mode: 'dry-run (aucune écriture)',
					headers: outHeaders,
					rows: mappedRows,
					row_count_preview: mappedRows.length
				});
				return;
			}

			if (isProcessModule(selectedModuleType)) {
				await runProcessNodeTest();
				return;
			}

			testError = 'Ce module ne peut pas être testé.';
		} catch (e) {
			testError = e instanceof Error ? e.message : String(e);
		} finally {
			testBusy = false;
		}
	}

	async function runSelectedModuleTest() {
		if (selectedIsSource || selectedIsTarget) {
			await runModuleTest();
			return;
		}
		if (isProcessModule(selectedModuleType)) {
			await runProcessNodeTest();
		}
	}

	async function runProcessNodeTest() {
		if (!flow || !editor || !selectedId) {
			testError = 'Aucun module sélectionné.';
			return;
		}
		testBusy = true;
		testError = null;
		testPreview = null;
		testTable = null;
		try {
			persistSelectedConfig();
			const result = await apiFetch<NodeTestResult>(
				`/api/flows/${flow.id}/nodes/${selectedId}/test`,
				{
					method: 'POST',
					body: JSON.stringify({ graph: editor.serialize(), limit: previewLimit })
				}
			);
			if (!result.ok) {
				testError = result.message;
				return;
			}
			const fields = (result.preview?.fields ?? []).map(String);
			const rows = (result.preview?.rows ?? []).map((row) =>
				(Array.isArray(row) ? row : []).map((c) => String(c ?? ''))
			);
			testTable = fields.length ? { fields, rows } : null;
			const drift = result.schema_drift
				? {
						added: result.schema_drift.added,
						removed: result.schema_drift.removed
					}
				: undefined;
			testPreview = formatPreview({
				message: result.message,
				fields,
				rows,
				schema_drift: drift
			});
		} catch (e) {
			testError = e instanceof Error ? e.message : String(e);
		} finally {
			testBusy = false;
		}
	}

	async function removeSelected() {
		if (!editor) return;
		const ids = editor.getSelectedIds();
		const targets = ids.length > 0 ? ids : selectedId ? [selectedId] : [];
		if (targets.length === 0) return;
		for (const id of targets) {
			await editor.removeNode(id);
			clipboardSourceId.update((cur) => (cur === id ? null : cur));
		}
		await editor.clearSelection();
		syncSelection(null);
		recordHistory();
	}

	function closeNodePopup() {
		syncSelection(null);
	}

	async function onConnectionCreated(created: Connection) {
		await loadConnections();
		selectedConnectionId = created.id;
		persistSelectedConfig();
	}

	async function saveAll() {
		if (!flow || !editor) return;
		saving = true;
		error = null;
		try {
			const graph = editor.serialize();
			flow = await apiFetch<Flow>(`/api/flows/${flow.id}`, {
				method: 'PUT',
				body: JSON.stringify({
					name: flowName.trim(),
					description: flowDescription,
					graph
				})
			});
			flowName = flow.name;
			flowDescription = flow.description ?? '';
			dirty = false;
			cacheFlow(flow);
			openFlows.stashDraft(flow.id, cloneGraph(graph));
			openFlows.setDirty(flow.id, false);
			openFlows.rename(flow.id, flow.name);
			committedGraph = cloneGraph(graph);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			saving = false;
		}
	}

	async function togglePublish() {
		if (!flow) return;
		publishing = true;
		error = null;
		try {
			if (dirty) await saveAll();
			const path = flow.published
				? `/api/flows/${flow.id}/unpublish`
				: `/api/flows/${flow.id}/publish`;
			flow = await apiFetch<Flow>(path, {
				method: 'POST',
				body: JSON.stringify(flow.published ? {} : { message: '' })
			});
			cacheFlow(flow);
			if (flow.published) {
				await loadWebhook();
				await loadSchedule();
			} else {
				webhookInfo = null;
				webhookSecretOnce = null;
				scheduleInfo = null;
			}
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			publishing = false;
		}
	}

	async function loadWebhook() {
		if (!flow || !$environment || !flow.published) {
			webhookInfo = null;
			return;
		}
		try {
			const res = await apiFetch<{ webhook: typeof webhookInfo }>(
				`/api/environments/${$environment.id}/flows/${flow.id}/webhook`
			);
			webhookInfo = res.webhook;
		} catch {
			webhookInfo = null;
		}
	}

	async function createOrRotateWebhook() {
		if (!flow || !$environment) return;
		webhookBusy = true;
		error = null;
		webhookSecretOnce = null;
		try {
			const res = await apiFetch<{
				id: string;
				url_path: string;
				secret: string;
				auth_mode?: string;
			}>(`/api/environments/${$environment.id}/webhooks`, {
				method: 'POST',
				body: JSON.stringify({ flow_id: flow.id, auth_mode: webhookAuthMode })
			});
			webhookSecretOnce = res.secret;
			webhookInfo = {
				id: res.id,
				enabled: true,
				url_path: res.url_path,
				auth_mode: res.auth_mode ?? webhookAuthMode
			};
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			webhookBusy = false;
		}
	}

	async function revokeWebhook() {
		if (!flow || !$environment) return;
		webhookBusy = true;
		error = null;
		try {
			await apiFetch(`/api/environments/${$environment.id}/flows/${flow.id}/webhook`, {
				method: 'DELETE'
			});
			webhookInfo = null;
			webhookSecretOnce = null;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			webhookBusy = false;
		}
	}

	async function loadSchedule() {
		if (!flow || !$environment || !flow.published) {
			scheduleInfo = null;
			return;
		}
		try {
			const res = await apiFetch<{ schedule: typeof scheduleInfo }>(
				`/api/environments/${$environment.id}/flows/${flow.id}/schedule`
			);
			scheduleInfo = res.schedule;
			if (res.schedule?.cron_expr) scheduleCron = res.schedule.cron_expr;
		} catch {
			scheduleInfo = null;
		}
	}

	async function upsertSchedule() {
		if (!flow || !$environment) return;
		scheduleBusy = true;
		error = null;
		try {
			const res = await apiFetch<{
				id: string;
				cron_expr: string;
				enabled: boolean;
				next_run_at?: string;
			}>(`/api/environments/${$environment.id}/schedules`, {
				method: 'POST',
				body: JSON.stringify({
					flow_id: flow.id,
					cron_expr: scheduleCron.trim(),
					enabled: true
				})
			});
			scheduleInfo = {
				id: res.id,
				cron_expr: res.cron_expr,
				enabled: res.enabled,
				next_run_at: res.next_run_at
			};
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			scheduleBusy = false;
		}
	}

	async function revokeSchedule() {
		if (!flow || !$environment) return;
		scheduleBusy = true;
		error = null;
		try {
			await apiFetch(`/api/environments/${$environment.id}/flows/${flow.id}/schedule`, {
				method: 'DELETE'
			});
			scheduleInfo = null;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			scheduleBusy = false;
		}
	}

	async function refreshHistory() {
		if (!flow) return;
		historyBusy = true;
		try {
			const q = new URLSearchParams({ flow_id: flow.id, limit: '50' });
			const res = await apiFetch<ExecutionListResponse>(`/api/executions?${q}`);
			historyItems = res.items;
		} catch (e) {
			pushLog('error', e instanceof Error ? e.message : String(e));
		} finally {
			historyBusy = false;
		}
	}

	async function openHistoryDetail(item: ExecutionListItem) {
		selectedHistoryId = item.id;
		selectedHistoryItem = item;
		historyDetailBusy = true;
		selectedHistoryLogs = null;
		try {
			selectedHistoryLogs = await apiFetch<ExecutionLogsResponse>(
				`/api/executions/${item.id}/logs`
			);
			const detail = await apiFetch<ExecutionDetail>(`/api/executions/${item.id}`);
			selectedHistoryItem = detail;
		} catch (e) {
			pushLog('error', e instanceof Error ? e.message : String(e));
		} finally {
			historyDetailBusy = false;
		}
	}

	async function cancelExecution(id: string) {
		await apiFetch(`/api/executions/${id}/cancel`, { method: 'POST' });
		if (liveExecutionId === id) {
			liveStatus = 'cancelled';
			pushLog('info', 'Exécution annulée');
			running = false;
		}
		if (selectedHistoryId === id && selectedHistoryItem) {
			await openHistoryDetail({ ...selectedHistoryItem, id });
		}
		await refreshHistory();
	}

	async function cancelSelectedHistory() {
		const id = selectedHistoryId;
		if (!id || !selectedHistoryItem) return;
		if (!['queued', 'running'].includes(selectedHistoryItem.status)) return;
		try {
			await cancelExecution(id);
		} catch (e) {
			pushLog('error', e instanceof Error ? e.message : String(e));
		}
	}

	async function cancelLiveRun() {
		const id = liveExecutionId;
		if (!id || !liveStatus || !['queued', 'running'].includes(liveStatus)) return;
		try {
			await cancelExecution(id);
		} catch (e) {
			pushLog('error', e instanceof Error ? e.message : String(e));
		}
	}

	function clearRunPoll() {
		if (runPollTimer) {
			clearTimeout(runPollTimer);
			runPollTimer = null;
		}
	}

	async function pollLiveExecution(executionId: string) {
		clearRunPoll();
		if (liveExecutionId !== executionId) return;
		try {
			const detail = await apiFetch<ExecutionListItem>(`/api/executions/${executionId}`);
			if (liveExecutionId !== executionId) return;
			liveStatus = detail.status;
			const logs = await apiFetch<ExecutionLogsResponse>(`/api/executions/${executionId}/logs`);
			if (liveExecutionId !== executionId) return;
			const next: RunLog[] = [];
			for (const node of logs.nodes) {
				for (const ev of node.events) {
					const level: LogLevel =
						ev.level === 'error' ? 'error' : ev.level === 'warn' ? 'info' : 'info';
					const at = new Date(ev.at).toLocaleTimeString('fr-FR', {
						hour: '2-digit',
						minute: '2-digit',
						second: '2-digit'
					});
					next.push({
						id: `${node.node_id}-${next.length}`,
						at: Number.isFinite(Date.parse(ev.at)) ? at : '—',
						level,
						message: `[${node.label}] ${ev.message}`
					});
				}
			}
			if (detail.error_summary && detail.status === 'failed') {
				next.push({
					id: `err-${Date.now()}`,
					at: new Date().toLocaleTimeString('fr-FR'),
					level: 'error',
					message: detail.error_summary
				});
			}
			runLogs = trimLogs(next, maxArchivedLogs);
			if (!isTerminal(detail.status)) {
				if (liveExecutionId === executionId) {
					runPollTimer = setTimeout(() => void pollLiveExecution(executionId), 1500);
				}
				return;
			}
			running = false;
			if (detail.status === 'succeeded') pushLog('success', statusLabel(detail.status));
			else if (detail.status === 'cancelled') pushLog('info', statusLabel(detail.status));
			await refreshHistory();
		} catch (e) {
			if (liveExecutionId !== executionId) return;
			running = false;
			pushLog('error', e instanceof Error ? e.message : String(e));
		}
	}

	async function runFlow() {
		if (!flow || !editor) return;
		running = true;
		error = null;
		logsMode = 'live';
		openLogsPanel();
		clearLogs();
		pushLog('info', 'Démarrage de l’exécution…');
		try {
			designIssues = collectDesignIssues(
			editor,
			new Set(connections.map((c) => c.id))
		);
			const blocking = designIssues.filter((i) => i.severity === 'error');
			if (blocking.length > 0) {
				rightPanel = 'design';
				const msg = `${blocking.length} erreur(s) de conception — corrigez avant d’exécuter.`;
				error = msg;
				pushLog('error', msg);
				running = false;
				return;
			}
			if (dirty) {
				pushLog('info', 'Enregistrement du flux avant exécution…');
				await saveAll();
			}
			if (error) {
				pushLog('error', error);
				running = false;
				return;
			}
			const graph = editor.serialize();
			const accepted = await apiFetch<RunAccepted>(`/api/flows/${flow.id}/run`, {
				method: 'POST',
				body: JSON.stringify({ graph })
			});
			liveExecutionId = accepted.id;
			liveStatus = accepted.status;
			pushLog('info', `Run ${accepted.id.slice(0, 8)}… (${statusLabel(accepted.status)})`);
			await refreshHistory();
			await pollLiveExecution(accepted.id);
		} catch (e) {
			const msg = e instanceof Error ? e.message : String(e);
			error = msg;
			pushLog('error', msg);
			running = false;
		}
	}

	$effect(() => {
		if (busy || !flow || !canvasEl) return;
		const current = flow;
		const canvas = canvasEl;
		// `loadedFlowId` / `editor` hors $state : lecture explicite sous untrack.
		if (
			untrack(() => loadedFlowId === current.id && !!editor && editorHost === canvas)
		) {
			return;
		}
		const seq = ++hydrateSeq;
		const tabDirty = getOpenFlows().tabs.find((t) => t.id === current.id)?.dirty ?? false;
		const snapshot = openFlows.peekDraft(current.id);
		const keepDirty = tabDirty && !!snapshot;
		if (tabDirty && !snapshot) {
			sessionDraftLost = true;
			untrack(() => openFlows.setDirty(current.id, false));
		}
		queueMicrotask(() => {
			void (async () => {
				hydrating = true;
				try {
					await ensureEditor();
					if (seq !== hydrateSeq) return;
					const ed = editor;
					if (!ed) {
						error = 'Impossible d’initialiser le canevas.';
						return;
					}
					const remoteGraph = normalizeGraph(current.graph);
					const graph = snapshot ? normalizeGraph(snapshot) : remoteGraph;
					await ed.load(graph, { fit: !snapshot });
					if (seq !== hydrateSeq) return;
					untrack(() => {
						openFlows.stashDraft(current.id, cloneGraph(ed.serialize()));
						cacheFlow({ ...current, graph: ed.serialize() as Flow['graph'] });
						openFlows.setDirty(current.id, keepDirty);
						clipboardSourceId.set(null);
						refreshDesignIssues();
					});
					maxArchivedLogs = clampMaxLogs(Number(graph.settings?.max_archived_logs ?? 500));
					ed.setSettings({ max_archived_logs: maxArchivedLogs });
					runLogs = trimLogs(restoreRunLogs(current.id), maxArchivedLogs);
					historyPast = [];
					historyFuture = [];
					committedGraph = cloneGraph(keepDirty ? remoteGraph : ed.serialize());
					clipboardMemo = null;
					clipboard = null;
					loadedFlowId = current.id;
					dirty = keepDirty;
					selectedHistoryId = null;
					selectedHistoryItem = null;
					selectedHistoryLogs = null;
					void refreshHistory();
				} catch (e) {
					if (seq !== hydrateSeq) return;
					error = e instanceof Error ? e.message : String(e);
					loadedFlowId = null;
				} finally {
					if (seq === hydrateSeq) hydrating = false;
				}
			})();
		});
	});

	function focusDesignIssue(issue: DesignIssue) {
		if (!editor || !issue.nodeId) return;
		if (!editor.getNode(issue.nodeId)) return;
		editor.selectNode(issue.nodeId);
		syncSelection(issue.nodeId);
	}
</script>

{#if $user && $environment}
	<div class="app">
		<header class="top">
			<div class="actions">
				<button type="button" class="primary" disabled={running || saving} onclick={runFlow}>
					{running ? 'Exécution…' : 'Exécuter'}
				</button>
				{#if running && liveExecutionId && liveStatus && ['queued', 'running'].includes(liveStatus)}
					<button
						type="button"
						class="ghost danger-text"
						onclick={() => void cancelLiveRun()}>Annuler</button
					>
				{/if}
				<button
					type="button"
					class:ghost={!dirty}
					class:save-needed={dirty}
					disabled={!dirty || saving}
					title={dirty ? 'Enregistrer (Ctrl+S)' : 'Aucun changement'}
					onclick={saveAll}
				>
					{saving ? 'Enregistrement…' : 'Enregistrer'}
				</button>
				<button
					type="button"
					class:published={!!flow?.published}
					class="ghost"
					disabled={publishing || saving || !flow}
					title={flow?.published
						? `Publié v${flow.published_version ?? '?'}`
						: 'Publier une version'}
					onclick={togglePublish}
				>
					{publishing
						? '…'
						: flow?.published
							? `Publié v${flow.published_version ?? ''}`
							: 'Publier'}
				</button>
				{#if flow?.published}
					<select
						class="cron-input"
						bind:value={webhookAuthMode}
						title="Auth webhook"
						aria-label="Mode auth webhook"
					>
						<option value="secret">secret</option>
						<option value="hmac">hmac</option>
					</select>
					<button
						type="button"
						class="ghost"
						disabled={webhookBusy}
						title="Webhook inbound (FT-34/45)"
						onclick={() => void createOrRotateWebhook()}
					>
						{webhookBusy
							? '…'
							: webhookInfo
								? 'Régénérer webhook'
								: 'Créer webhook'}
					</button>
					{#if webhookInfo}
						<button
							type="button"
							class="ghost danger-text"
							disabled={webhookBusy}
							onclick={() => void revokeWebhook()}
						>
							Révoquer webhook
						</button>
					{/if}
					<input
						class="cron-input"
						type="text"
						bind:value={scheduleCron}
						placeholder="*/15 * * * *"
						title="Expression cron (UTC)"
						aria-label="Expression cron"
					/>
					<button
						type="button"
						class="ghost"
						disabled={scheduleBusy}
						onclick={() => void upsertSchedule()}
					>
						{scheduleBusy ? '…' : scheduleInfo ? 'Maj planif' : 'Planifier'}
					</button>
					{#if scheduleInfo}
						<button
							type="button"
							class="ghost danger-text"
							disabled={scheduleBusy}
							onclick={() => void revokeSchedule()}
						>
							Révoquer planif
						</button>
					{/if}
				{/if}
				<button
					type="button"
					class="icon-btn"
					disabled={!canUndo}
					title="Annuler (Ctrl+Z)"
					aria-label="Annuler"
					onclick={() => undo()}
				>
					<svg viewBox="0 0 24 24" aria-hidden="true"
						><path
							fill="currentColor"
							d="M12.5 8c-2.65 0-5.05.99-6.9 2.6L2 7v9h9l-3.62-3.62c1.39-1.16 3.16-1.88 5.12-1.88 3.54 0 6.55 2.31 7.6 5.5l2.37-.78C21.08 11.03 17.15 8 12.5 8z"
						/></svg
					>
				</button>
				<button
					type="button"
					class="icon-btn"
					disabled={!canRedo}
					title="Rétablir (Ctrl+Y)"
					aria-label="Rétablir"
					onclick={() => redo()}
				>
					<svg viewBox="0 0 24 24" aria-hidden="true"
						><path
							fill="currentColor"
							d="M18.4 10.6C16.55 8.99 14.15 8 11.5 8c-4.65 0-8.58 3.03-9.96 7.22l2.37.78c1.05-3.19 4.05-5.5 7.59-5.5 1.95 0 3.73.72 5.12 1.88L13 16h9V7l-3.6 3.6z"
						/></svg
					>
				</button>
				<button
					type="button"
					class="icon-btn"
					disabled={!selectedId}
					title="Dupliquer (Ctrl+D)"
					aria-label="Dupliquer"
					onclick={() => void duplicateSelected()}
				>
					<svg viewBox="0 0 24 24" aria-hidden="true"
						><path
							fill="currentColor"
							d="M16 1H4c-1.1 0-2 .9-2 2v14h2V3h12V1zm3 4H8c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h11c1.1 0 2-.9 2-2V7c0-1.1-.9-2-2-2zm0 16H8V7h11v14z"
						/></svg
					>
				</button>
				{#if zoomPercent !== 100}
					<span class="zoom-pct" title="Zoom actuel">{zoomPercent}%</span>
				{/if}
				<button
					type="button"
					class="icon-btn"
					title="Ranger les modules"
					aria-label="Ranger les modules"
					disabled={!flow || busy || hydrating}
					onclick={() => void editor?.arrangeInSequence()}
				>
					<svg viewBox="0 0 24 24" aria-hidden="true"
						><path
							fill="currentColor"
							d="M3 7h6v10H3V7zm8 0h6v10h-6V7zm8 0h2v10h-2V7z"
						/></svg
					>
				</button>
				<button
					type="button"
					class="icon-btn"
					title="Réinitialiser la vue (100 % · centrer)"
					aria-label="Réinitialiser la vue"
					onclick={() => void editor?.resetView()}
				>
					<svg viewBox="0 0 24 24" aria-hidden="true"
						><path
							fill="currentColor"
							d="M12 8c-2.21 0-4 1.79-4 4s1.79 4 4 4 4-1.79 4-4-1.79-4-4-4zm-7 7H3v4c0 1.1.9 2 2 2h4v-2H5v-4zM5 5h4V3H5c-1.1 0-2 .9-2 2v4h2V5zm14-2h-4v2h4v4h2V5c0-1.1-.9-2-2-2zm0 16h-4v2h4c1.1 0 2-.9 2-2v-4h-2v4z"
						/></svg
					>
				</button>
			</div>
		</header>

			{#if sessionDraftLost}
				<p class="banner-warn" role="status">
					Brouillon non restauré après rechargement — version enregistrée chargée.
					<button type="button" class="ghost" onclick={() => (sessionDraftLost = false)}
						>OK</button
					>
				</p>
			{/if}
			{#if error}
				<p class="banner-error" role="alert">{error}</p>
			{/if}
			{#if webhookSecretOnce}
				<p class="banner-ok" role="status">
					Secret webhook (une seule fois) :
					<code>{webhookSecretOnce}</code>
					— URL : <code>{webhookInfo?.url_path ?? ''}</code>
					<button type="button" class="ghost" onclick={() => (webhookSecretOnce = null)}
						>OK</button
					>
				</p>
			{:else if webhookInfo}
				<p class="banner-ok" role="status">
					Webhook ({webhookInfo.auth_mode ?? 'secret'}) : <code>{webhookInfo.url_path}</code>
					{#if (webhookInfo.auth_mode ?? 'secret') === 'hmac'}
						(header <code>X-BorderFlow-Signature</code> HMAC-SHA256)
					{:else}
						(header <code>X-BorderFlow-Secret</code>)
					{/if}
				</p>
			{/if}
			{#if scheduleInfo}
				<p class="banner-ok" role="status">
					Planif : <code>{scheduleInfo.cron_expr}</code>
					{#if scheduleInfo.next_run_at}
						— prochain : <code>{scheduleInfo.next_run_at}</code>
					{/if}
				</p>
			{/if}

		{#if (busy || hydrating) && !flow}
			<div class="pad load-block">
				<p class="muted">Chargement…</p>
				<button type="button" class="ghost" onclick={() => goto('/')}>Accueil</button>
			</div>
		{:else if error && !flow}
			<div class="pad load-block">
				<p class="banner-error" role="alert">{error}</p>
				<button type="button" class="ghost" onclick={() => goto('/')}>Accueil</button>
			</div>
		{:else if flow}
			<div class="studio">
				<aside class="modules-rail">
					<ul>
						{#each PALETTE_MODULES as mod}
							<li>
								<button
									type="button"
									class="module"
									style:--accent={mod.accent}
									title={mod.label}
									aria-label={mod.label}
									draggable="true"
									ondragstart={(e) => onPaletteDragStart(e, mod.type)}
									onclick={() => addModule(mod.type)}
								>
									<span class="swatch" aria-hidden="true">
										<ModuleIcon type={mod.type} />
									</span>
									<span class="module-label">{mod.label}</span>
								</button>
							</li>
						{/each}
					</ul>
				</aside>

				<div class="center-column">
					<div
						class="canvas-wrap"
						bind:this={stageEl}
						role="application"
						tabindex="0"
						aria-label="Schéma du flux — flèches sélection, Maj+flèches déplacer, C liaison, Entrée confirmer, Échap annuler, Suppr supprimer."
						ondragover={(e) => e.preventDefault()}
						ondrop={onCanvasDrop}
						onclick={(e) => {
							if (e.target === stageEl || e.target === canvasEl) {
								stageEl?.focus({ preventScroll: true });
							}
						}}
					>
						<p class="sr-only" aria-live="polite">{canvasAnnounce}</p>
						{#if busy || hydrating}
							<div class="canvas-busy" role="status">Chargement…</div>
						{/if}
						{#if wireFlash}
							<div class="wire-flash" role="status">{wireFlash}</div>
						{/if}
						<div class="canvas" bind:this={canvasEl}></div>
					</div>

					<ModuleEditorShell
						flowId={flow?.id ?? ''}
						moduleKind={selectedModuleType}
						moduleLabel={selectedKind}
						bind:name={selectedLabel}
						bind:editorMode={shellEditorMode}
						bind:previewLimit
						bind:previewMode
						{testBusy}
						{testPreview}
						{testTable}
						{testError}
						onPersist={persistSelectedConfig}
						onTest={() => void runSelectedModuleTest()}
						onClear={closeNodePopup}
						onDuplicate={() => void duplicateSelected()}
						onDelete={() => void removeSelected()}
						onPreviewLimitChange={(limit) => {
							previewLimit = limit;
							void runSelectedModuleTest();
						}}
					>
						{#if selectedIsSource || selectedIsTarget}
							<IoPanel
								mode={selectedIsSource ? 'source' : 'target'}
								allowModeSwitch={selectedIsConnection}
								{connections}
								bind:connectionId={selectedConnectionId}
								bind:path={selectedPath}
								bind:format={selectedFormat}
								bind:separators={selectedSeparators}
								bind:sheet={selectedSheet}
								bind:sheets={selectedSheets}
								bind:xmlRowTag={selectedXmlRowTag}
								bind:fixedWidths={selectedFixedWidths}
								bind:htmlTableIndex={selectedHtmlTableIndex}
								bind:table={selectedTable}
								bind:query={selectedQuery}
								bind:limit={selectedLimit}
								bind:truncate={selectedTruncate}
								bind:connectorMode={selectedConnectorMode}
								bind:s3Path={selectedS3Path}
								bind:iamRole={selectedIamRole}
								bind:eosMode={selectedEosMode}
								bind:mongoDatabase={selectedMongoDatabase}
								bind:collection={selectedCollection}
								bind:filter={selectedFilter}
								bind:graphqlSubscription={selectedGraphqlSubscription}
								bind:redisOperation={selectedRedisOperation}
								bind:redisKey={selectedRedisKey}
								bind:redisPattern={selectedRedisPattern}
								bind:esIndex={selectedEsIndex}
								bind:httpMethod={selectedHttpMethod}
								bind:itemsPath={selectedItemsPath}
								bind:paginationMode={selectedPaginationMode}
								bind:pageParam={selectedPageParam}
								bind:cursorPath={selectedCursorPath}
								bind:maxPages={selectedMaxPages}
								bind:schemaFields
								{incomingFields}
								bind:fieldMappings
								{fieldsBusy}
								{fieldsError}
								{dragSourceField}
								onPersist={persistSelectedConfig}
								onModeChange={(m) => void onConnectionModeChange(m)}
								onCreateConnection={() => (createDialogOpen = true)}
								onBrowsePath={() => (pathBrowserOpen = true)}
								onPickSheets={() => void openSheetPicker()}
								onFormatChange={onIoFormatChange}
								onLoadFields={loadSchemaFields}
								onGraphqlIntrospect={graphqlIntrospect}
								onAddField={addSchemaField}
								onUpdateField={updateSchemaField}
								onRemoveField={removeSchemaField}
								onAutoMapExact={autoMapExact}
								onAutoMapApprox={autoMapApproximate}
								onClearMappings={clearAllMappings}
								onAssign={assignMapping}
								onClearMapping={clearMapping}
								onIncomingDragStart={onIncomingDragStart}
								onIncomingDragEnd={() => (dragSourceField = null)}
								onTargetDrop={onTargetDrop}
							/>
						{:else if selectedModuleType && isProcessModule(selectedModuleType)}
							<ProcessPanel
								moduleType={selectedModuleType}
								bind:tab={processPopupTab}
								{incomingFields}
								{joinLeftFields}
								{joinRightFields}
								bind:incomingMode
								bind:incomingSelection
								bind:filterExpression
								bind:filterLanguage
								bind:switchField
								bind:switchCases
								bind:transformVars
								bind:joinType
								bind:joinLeftKey
								bind:joinRightKey
								bind:joinPrefixRight
								bind:joinRightPrefix
								bind:scriptLanguage
								bind:scriptSource
								bind:scriptMode
								bind:sortKeys
								bind:dedupeKeys
								bind:dedupeKeep
								bind:aggGroupBy
								bind:aggMetrics
								bind:ifExpression
								bind:aggSubTab
								onPersist={persistSelectedConfig}
								onAppendFilter={appendToFilter}
								onAddSwitchCase={addSwitchCase}
								onUpdateSwitchCase={updateSwitchCase}
								onRemoveSwitchCase={removeSwitchCase}
								onAddTransformVar={addTransformVar}
								onUpdateTransformVar={updateTransformVar}
								onRemoveTransformVar={removeTransformVar}
								onInsertTransformExpr={insertIntoTransformExpr}
								onAddSortKey={addSortKey}
								onUpdateSortKey={updateSortKey}
								onRemoveSortKey={removeSortKey}
								onToggleDedupeKey={toggleDedupeKey}
								onAddAggMetric={addAggMetric}
								onUpdateAggMetric={updateAggMetric}
								onRemoveAggMetric={removeAggMetric}
								onToggleGroupBy={toggleGroupBy}
								onAppendIfExpr={appendToIfExpr}
								onToggleIncomingField={toggleIncomingField}
							/>
						{/if}
					</ModuleEditorShell>
				</div>

				<aside class="tools" class:collapsed={rightCollapsed} class:open={!!rightPanel && !rightCollapsed}>
					<div class="tool-icons">
						<button
							type="button"
							class="tool-icon"
							class:active={rightPanel === 'info'}
							aria-label="Informations du flux"
							title="Informations du flux"
							onclick={() => toggleRightPanel('info')}
						>
							<svg viewBox="0 0 24 24" aria-hidden="true">
								<path
									fill="currentColor"
									d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zm0 2.5L17.5 8H14zM8 12h8v2H8zm0 4h8v2H8zm0-8h3v2H8z"
								/>
							</svg>
						</button>
						<button
							type="button"
							class="tool-icon"
							class:active={rightPanel === 'logs'}
							aria-label="Logs d’exécution"
							title="Logs d’exécution"
							onclick={() => toggleRightPanel('logs')}
						>
							<svg viewBox="0 0 24 24" aria-hidden="true">
								<path
									fill="currentColor"
									d="M4 4h16v2H4zm0 5h16v2H4zm0 5h10v2H4zm0 5h7v2H4z"
								/>
							</svg>
							{#if runLogs.length > 0}
								<span class="badge">{runLogs.length > 99 ? '99+' : runLogs.length}</span>
							{/if}
						</button>
						<button
							type="button"
							class="tool-icon"
							class:active={rightPanel === 'design'}
							aria-label="Erreurs de conception"
							title="Erreurs de conception"
							onclick={() => {
								refreshDesignIssues();
								toggleRightPanel('design');
							}}
						>
							<svg viewBox="0 0 24 24" aria-hidden="true">
								<path
									fill="currentColor"
									d="M12 2 1 21h22L12 2zm0 3.99L19.53 19H4.47L12 5.99zM11 10v4h2v-4h-2zm0 6v2h2v-2h-2z"
								/>
							</svg>
							{#if designIssues.length > 0}
								<span
									class="badge"
									class:badge-danger={designErrorCount > 0}
									class:badge-warn={designErrorCount === 0}
								>
									{designIssues.length > 99 ? '99+' : designIssues.length}
								</span>
							{/if}
						</button>
						<button
							type="button"
							class="tool-icon collapse"
							aria-label={rightCollapsed ? 'Déplier le panneau' : 'Replier le panneau'}
							title={rightCollapsed ? 'Déplier' : 'Replier'}
							onclick={() => {
								rightCollapsed = !rightCollapsed;
								if (rightCollapsed) rightPanel = null;
							}}
						>
							<svg viewBox="0 0 24 24" aria-hidden="true">
								{#if rightCollapsed}
									<path fill="currentColor" d="M15.41 7.41 14 6l-6 6 6 6 1.41-1.41L10.83 12z" />
								{:else}
									<path fill="currentColor" d="M8.59 16.59 13.17 12 8.59 7.41 10 6l6 6-6 6z" />
								{/if}
							</svg>
						</button>
					</div>

					{#if !rightCollapsed && rightPanel === 'info'}
						<div class="tool-panel">
							<h2>Flux</h2>
							<label>
								Nom
								<input type="text" bind:value={flowName} oninput={markMetaDirty} />
							</label>
							<label>
								Description
								<textarea rows="5" bind:value={flowDescription} oninput={markMetaDirty}></textarea>
							</label>
							<label>
								Logs max à archiver
								<select
									class="compact"
									bind:value={maxArchivedLogs}
									onchange={onMaxLogsChange}
								>
									{#each MAX_LOG_OPTIONS as opt}
										<option value={opt}>{opt}</option>
									{/each}
								</select>
							</label>
						</div>
					{:else if !rightCollapsed && rightPanel === 'logs'}
						<div class="tool-panel logs-panel">
							<div class="logs-head">
								<h2>Logs</h2>
								<div class="logs-actions">
									{#if logsMode === 'live'}
										<button
											type="button"
											class="icon-btn"
											disabled={runLogs.length === 0}
											title="Télécharger"
											aria-label="Télécharger"
											onclick={downloadLogs}
										>
											<svg viewBox="0 0 24 24" aria-hidden="true"
												><path
													fill="currentColor"
													d="M19 9h-4V3H9v6H5l7 7 7-7zM5 18v2h14v-2H5z"
												/></svg
											>
										</button>
										<button
											type="button"
											class="icon-btn"
											disabled={runLogs.length === 0}
											title="Effacer"
											aria-label="Effacer"
											onclick={clearLogs}
										>
											<svg viewBox="0 0 24 24" aria-hidden="true"
												><path
													fill="currentColor"
													d="M6 19c0 1.1.9 2 2 2h8c1.1 0 2-.9 2-2V7H6v12zM19 4h-3.5l-1-1h-5l-1 1H5v2h14V4z"
												/></svg
											>
										</button>
									{:else}
										<button
											type="button"
											class="icon-btn"
											title="Actualiser"
											aria-label="Actualiser"
											onclick={() => void refreshHistory()}
										>
											<svg viewBox="0 0 24 24" aria-hidden="true"
												><path
													fill="currentColor"
													d="M17.65 6.35A7.95 7.95 0 0 0 12 4V1L7 6l5 5V7c2.76 0 5 2.24 5 5a5 5 0 0 1-8.9 3.1L6.7 16.5A7.97 7.97 0 0 0 20 12c0-2.21-.9-4.21-2.35-5.65zM6 12c0-1.48.54-2.83 1.44-3.88L9.7 9.94A3 3 0 0 0 9 12c0 1.66 1.34 3 3 3v-3l5 5-5 5v-3a7 7 0 0 1-6-10.65C4.73 9.26 4 10.56 4 12c0 4.42 3.58 8 8 8v-2c-3.31 0-6-2.69-6-6z"
												/></svg
											>
										</button>
									{/if}
								</div>
							</div>
							<div class="sidebar-tabs logs-tabs" role="tablist">
								<button
									type="button"
									role="tab"
									class:active={logsMode === 'live'}
									aria-selected={logsMode === 'live'}
									onclick={() => (logsMode = 'live')}>Live</button
								>
								<button
									type="button"
									role="tab"
									class:active={logsMode === 'history'}
									aria-selected={logsMode === 'history'}
									onclick={() => {
										logsMode = 'history';
										void refreshHistory();
									}}>Historique</button
								>
							</div>
							{#if logsMode === 'live'}
								{#if liveStatus}
									<p class="fields-meta live-status">
										{#if liveExecutionId}
											<ExecutionStatusBadge status={liveStatus} />
											<span class="mono">{liveExecutionId.slice(0, 8)}</span>
											{#if ['queued', 'running'].includes(liveStatus)}
												<button
													type="button"
													class="ghost compact danger-text"
													onclick={() => void cancelLiveRun()}>Annuler</button
												>
											{/if}
										{/if}
									</p>
								{/if}
								{#if runLogs.length === 0}
									<p class="fields-meta">Aucun log.</p>
								{:else}
									<ul class="log-list">
										{#each runLogs as log (log.id)}
											<li class:success={log.level === 'success'} class:error={log.level === 'error'}>
												<span class="log-time">{log.at}</span>
												<span class="log-msg">{log.message}</span>
											</li>
										{/each}
									</ul>
								{/if}
							{:else if selectedHistoryId && selectedHistoryItem}
								<div class="hist-detail">
									<div class="hist-detail-head">
										<button
											type="button"
											class="ghost compact"
											onclick={() => {
												selectedHistoryId = null;
												selectedHistoryItem = null;
												selectedHistoryLogs = null;
											}}>← Liste</button
										>
										<ExecutionStatusBadge status={selectedHistoryItem.status} />
										{#if selectedHistoryId}
											<a class="ops-link" href={`/ops/executions/${selectedHistoryId}`}>Ops</a>
										{/if}
									</div>
									<p class="fields-meta">
										{formatWhen(selectedHistoryItem.started_at ?? selectedHistoryItem.created_at)}
										· {formatDuration(
											selectedHistoryItem.started_at,
											selectedHistoryItem.finished_at
										)}
									</p>
									{#if selectedHistoryItem.error_summary}
										<p class="hist-err">{selectedHistoryItem.error_summary}</p>
									{/if}
									{#if ['queued', 'running'].includes(selectedHistoryItem.status)}
										<button
											type="button"
											class="ghost compact danger-text"
											onclick={() => void cancelSelectedHistory()}>Annuler</button
										>
									{/if}
									{#if historyDetailBusy}
										<p class="fields-meta">Chargement…</p>
									{:else if selectedHistoryLogs}
										<ExecutionLogTree nodes={selectedHistoryLogs.nodes} />
									{/if}
								</div>
							{:else if historyBusy}
								<p class="fields-meta">Chargement…</p>
							{:else if historyItems.length === 0}
								<p class="fields-meta">Aucune exécution.</p>
							{:else}
								<ul class="design-list hist-list">
									{#each historyItems as item (item.id)}
										<li>
											<button
												type="button"
												class="design-item"
												onclick={() => void openHistoryDetail(item)}
											>
												<ExecutionStatusBadge status={item.status} />
												<span class="design-msg">
													{formatWhen(item.started_at ?? item.created_at)} · {item.trigger}
													{#if item.error_summary}
														— {item.error_summary}
													{/if}
												</span>
											</button>
										</li>
									{/each}
								</ul>
							{/if}
						</div>
					{:else if !rightCollapsed && rightPanel === 'design'}
						<div class="tool-panel design-panel">
							<div class="logs-head">
								<h2>Conception</h2>
								<button
									type="button"
									class="icon-btn"
									title="Actualiser"
									aria-label="Actualiser"
									onclick={() => refreshDesignIssues()}
								>
									<svg viewBox="0 0 24 24" aria-hidden="true"
										><path
											fill="currentColor"
											d="M17.65 6.35A7.95 7.95 0 0 0 12 4V1L7 6l5 5V7c2.76 0 5 2.24 5 5a5 5 0 0 1-8.9 3.1L6.7 16.5A7.97 7.97 0 0 0 20 12c0-2.21-.9-4.21-2.35-5.65zM6 12c0-1.48.54-2.83 1.44-3.88L9.7 9.94A3 3 0 0 0 9 12c0 1.66 1.34 3 3 3v-3l5 5-5 5v-3a7 7 0 0 1-6-10.65C4.73 9.26 4 10.56 4 12c0 4.42 3.58 8 8 8v-2c-3.31 0-6-2.69-6-6z"
										/></svg
									>
								</button>
							</div>
							{#if designIssues.length === 0}
								<p class="fields-meta">Rien à signaler.</p>
							{:else}
								<ul class="design-list">
									{#each designIssues as issue (issue.id)}
										<li class:error={issue.severity === 'error'} class:warning={issue.severity === 'warning'}>
											{#if issue.nodeId}
												<button
													type="button"
													class="design-item"
													title={issue.severity === 'error' ? 'Erreur' : 'Avertissement'}
													onclick={() => focusDesignIssue(issue)}
												>
													<span class="design-sev" aria-hidden="true">
														{#if issue.severity === 'error'}
															<svg viewBox="0 0 24 24"
																><path
																	fill="currentColor"
																	d="M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm1 15h-2v-2h2v2zm0-4h-2V7h2v6z"
																/></svg
															>
														{:else}
															<svg viewBox="0 0 24 24"
																><path
																	fill="currentColor"
																	d="M1 21h22L12 2 1 21zm12-3h-2v-2h2v2zm0-4h-2v-4h2v4z"
																/></svg
															>
														{/if}
													</span>
													<span class="design-msg">{issue.message}</span>
												</button>
											{:else}
												<div
													class="design-item static"
													title={issue.severity === 'error' ? 'Erreur' : 'Avertissement'}
												>
													<span class="design-sev" aria-hidden="true">
														{#if issue.severity === 'error'}
															<svg viewBox="0 0 24 24"
																><path
																	fill="currentColor"
																	d="M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm1 15h-2v-2h2v2zm0-4h-2V7h2v6z"
																/></svg
															>
														{:else}
															<svg viewBox="0 0 24 24"
																><path
																	fill="currentColor"
																	d="M1 21h22L12 2 1 21zm12-3h-2v-2h2v2zm0-4h-2v-4h2v4z"
																/></svg
															>
														{/if}
													</span>
													<span class="design-msg">{issue.message}</span>
												</div>
											{/if}
										</li>
									{/each}
								</ul>
							{/if}
						</div>
					{/if}
				</aside>
			</div>
		{/if}
	</div>
{/if}

{#if $environment}
	<ConnectionCreateDialog
		open={createDialogOpen}
		environmentId={$environment.id}
		oncreated={onConnectionCreated}
		onclose={() => (createDialogOpen = false)}
	/>
	<PathBrowser
		open={pathBrowserOpen}
		environmentId={$environment.id}
		mode="connection"
		connectionId={selectedConnectionId}
		title="Choisir un fichier"
		allowFiles={true}
		onselect={(p) => {
			selectedPath = p;
			schemaFields = [];
			const fromPath = formatFromSpreadsheetPath(p);
			if (fromPath) selectedFormat = fromPath;
			persistSelectedConfig();
			if (pathLooksSpreadsheet(p) && selectedIsSource) {
				void openSheetPicker();
			}
		}}
		onclose={() => (pathBrowserOpen = false)}
	/>
	<SheetPickerDialog
		open={sheetPickerOpen}
		sheets={sheetPickerSheets}
		selected={selectedSheets.length ? selectedSheets : selectedSheet ? [selectedSheet] : []}
		busy={sheetPickerBusy}
		error={sheetPickerError}
		onconfirm={applySheetSelection}
		oncancel={() => (sheetPickerOpen = false)}
	/>
{/if}

<style>
	.app {
		position: absolute;
		inset: 0;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		overflow: hidden;
		background: var(--paper);
	}

	.top {
		display: flex;
		justify-content: flex-end;
		gap: 1rem;
		flex-wrap: wrap;
		align-items: center;
		padding: 0.55rem clamp(0.85rem, 2vw, 1.25rem);
		border-bottom: 1px solid var(--line);
		background: color-mix(in srgb, var(--surface) 88%, transparent);
	}

	.actions {
		display: flex;
		gap: 0.45rem;
		flex-wrap: wrap;
		align-items: center;
	}

	.top button {
		border: 1px solid var(--line);
		background: var(--surface);
		border-radius: 999px;
		padding: 0.5rem 0.9rem;
		cursor: pointer;
	}

	.primary {
		border: 0 !important;
		background: var(--accent) !important;
		color: #f7fff9;
		font-weight: 600;
	}

	.ghost {
		background: transparent !important;
	}

	.actions .save-needed {
		border: 0 !important;
		background: #b45309 !important;
		color: #fff8f0;
		font-weight: 600;
	}

	.ghost.published {
		border-color: color-mix(in oklab, var(--accent) 55%, var(--line));
		color: var(--accent);
		font-weight: 600;
	}

	.actions .ghost:disabled {
		opacity: 1;
		cursor: not-allowed;
		color: color-mix(in srgb, var(--ink-muted) 88%, var(--line));
		border-color: color-mix(in srgb, var(--line) 80%, transparent);
	}

	.icon-btn {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 2.35rem;
		height: 2.35rem;
		padding: 0 !important;
		border: 1px solid var(--line);
		border-radius: 999px;
		background: var(--surface);
		color: var(--ink);
		cursor: pointer;
	}

	.icon-btn svg {
		width: 1.15rem;
		height: 1.15rem;
		display: block;
	}

	.zoom-pct {
		min-width: 2.75rem;
		padding: 0.2rem 0.45rem;
		border-radius: 999px;
		border: 1px solid var(--line);
		background: var(--surface);
		color: var(--ink-muted);
		font-size: 0.78rem;
		font-weight: 650;
		font-variant-numeric: tabular-nums;
		text-align: center;
		line-height: 1.2;
	}

	.icon-btn:disabled {
		opacity: 1;
		cursor: not-allowed;
		color: color-mix(in srgb, var(--ink-muted) 88%, var(--line));
		border-color: color-mix(in srgb, var(--line) 88%, transparent);
		background: color-mix(in srgb, var(--paper-deep) 45%, var(--surface));
	}

	.icon-btn:not(:disabled):hover {
		border-color: color-mix(in srgb, var(--accent) 45%, var(--line));
		color: var(--accent);
	}

	.banner-error {
		margin: 0;
		padding: 0.55rem 1.25rem;
		background: color-mix(in srgb, var(--danger) 12%, white);
		color: var(--danger);
	}

	.banner-ok {
		margin: 0;
		padding: 0.55rem 1.25rem;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem 0.75rem;
		background: color-mix(in srgb, var(--ok, #15803d) 10%, white);
		color: var(--ink);
		font-size: 0.9rem;
	}

	.banner-ok code {
		font-size: 0.85em;
		word-break: break-all;
	}

	.cron-input {
		width: 8.5rem;
		font: inherit;
		font-size: 0.85rem;
		padding: 0.35rem 0.5rem;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: #fff;
	}

	.banner-warn {
		margin: 0;
		padding: 0.55rem 1.25rem;
		display: flex;
		align-items: center;
		gap: 0.75rem;
		background: color-mix(in srgb, var(--warn, #b45309) 12%, white);
		color: var(--warn, #b45309);
		font-size: 0.9rem;
	}

	.pad,
	.muted {
		color: var(--ink-muted);
	}

	.pad {
		padding: 1.5rem;
	}

	.studio {
		min-height: 0;
		display: grid;
		grid-template-columns: minmax(9.5rem, 11.5rem) minmax(0, 1fr) auto;
		overflow: hidden;
	}

	.modules-rail {
		border-right: 1px solid var(--line);
		background: color-mix(in srgb, var(--paper-deep) 40%, var(--surface));
		padding: 0.75rem 0.55rem;
		overflow: auto;
	}

	.modules-rail ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.4rem;
	}

	.module {
		width: 100%;
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		gap: 0.5rem;
		align-items: center;
		text-align: left;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: #fffdf8;
		padding: 0.45rem 0.55rem;
		cursor: grab;
		color: var(--ink);
		font: inherit;
	}

	.module:hover {
		border-color: color-mix(in srgb, var(--accent) 45%, var(--line));
	}

	.swatch {
		display: grid;
		place-items: center;
		width: 1.75rem;
		height: 1.75rem;
		border-radius: 9px;
		background: color-mix(in srgb, var(--accent) 16%, white);
		color: var(--accent);
	}

	.module-label {
		font-size: 0.88rem;
		font-weight: 650;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.center-column {
		min-width: 0;
		min-height: 0;
		display: flex;
		flex-direction: column;
		position: relative;
	}

	.canvas-wrap {
		flex: 1 1 auto;
		min-height: 0;
		position: relative;
		background: color-mix(in srgb, var(--paper) 70%, white);
	}

	.canvas-busy {
		position: absolute;
		inset: 0;
		z-index: 25;
		display: grid;
		place-items: center;
		background: color-mix(in srgb, var(--paper) 72%, transparent);
		color: var(--ink-muted);
		font-size: 0.9rem;
		pointer-events: none;
	}

	.load-block {
		display: grid;
		gap: 0.75rem;
		justify-items: start;
		align-content: start;
		padding-top: 1.5rem;
	}

	.wire-flash {
		position: absolute;
		z-index: 30;
		top: 0.75rem;
		left: 50%;
		transform: translateX(-50%);
		max-width: min(22rem, calc(100% - 1.5rem));
		padding: 0.4rem 0.75rem;
		border-radius: 999px;
		border: 1px solid var(--line);
		background: color-mix(in srgb, #fffdf8 92%, transparent);
		box-shadow: var(--shadow);
		font-size: 0.82rem;
		font-weight: 600;
		color: var(--ink);
		pointer-events: none;
	}

	.canvas {
		position: absolute;
		inset: 0;
		overflow: hidden;
	}

	.fields-meta {
		margin: 0;
		font-size: 0.8rem;
		color: var(--ink-muted);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.chip-row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.3rem;
	}

	.chip-row.tight {
		margin-top: 0.25rem;
	}

	.chip-ro {
		border: 1px solid var(--line);
		border-radius: 999px;
		padding: 0.2rem 0.55rem;
		font-size: 0.75rem;
		color: var(--ink-muted);
		background: color-mix(in srgb, var(--paper-deep) 35%, white);
	}

	.var-list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.45rem;
	}

	.var-list > li {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		gap: 0.35rem;
		align-items: center;
	}

	.var-list .var-item {
		grid-template-columns: 1fr;
		border: 1px solid var(--line);
		border-radius: 10px;
		padding: 0.45rem;
		background: #fffdf8;
	}

	.expr-row {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		gap: 0.35rem;
		align-items: center;
	}

	.fields-list.compact {
		min-height: 0;
		flex: 0 1 auto;
		max-height: 14rem;
	}

	.fields-list.compact .ftype-ro {
		margin-left: auto;
	}

	.fields-list {
		list-style: none;
		margin: 0;
		padding: 0;
		border: 1px solid var(--line);
		border-radius: 10px;
		overflow: auto;
		flex: 1 1 auto;
		min-height: 6rem;
		background: white;
	}

	.fields-list li {
		display: grid;
		grid-template-columns: 1.6rem minmax(0, 1fr) auto;
		gap: 0.35rem;
		align-items: center;
		padding: 0.4rem 0.55rem;
		border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent);
		font-size: 0.85rem;
	}

	.fields-list li:last-child {
		border-bottom: 0;
	}

	.fields-list .idx {
		color: var(--ink-muted);
		font-size: 0.72rem;
		font-variant-numeric: tabular-nums;
	}

	.fields-list .fname {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-weight: 600;
	}

	.fields-list .ftype {
		width: auto;
		min-width: 6.2rem;
		height: 1.85rem !important;
		max-height: 1.85rem !important;
		padding: 0.2rem 0.35rem !important;
		font-size: 0.78rem;
	}

	.ftype-ro {
		font-size: 0.75rem;
		color: var(--ink-muted);
		white-space: nowrap;
	}

	.seps {
		margin: 0;
		padding: 0.55rem 0.65rem;
		border: 1px solid var(--line);
		border-radius: 10px;
		display: grid;
		gap: 0.35rem;
	}

	.seps legend {
		padding: 0 0.25rem;
		font-size: 0.78rem;
		color: var(--ink-muted);
	}

	.sep-check {
		display: flex !important;
		align-items: center;
		gap: 0.45rem;
		grid-template-columns: none !important;
		font-size: 0.82rem;
		color: var(--ink);
	}

	.sep-check input {
		width: auto !important;
		height: auto !important;
		max-height: none !important;
	}

	.map-actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
	}

	.ghost-btn {
		border: 1px solid var(--line);
		background: white;
		border-radius: 999px;
		padding: 0.35rem 0.7rem;
		font: inherit;
		font-size: 0.78rem;
		cursor: pointer;
		color: var(--ink);
	}

	.ghost-btn:hover {
		border-color: color-mix(in srgb, var(--accent) 40%, var(--line));
	}

	.map-board {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0.55rem;
		min-height: 10rem;
		flex: 1 1 auto;
	}

	.map-col {
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
		min-width: 0;
		min-height: 0;
	}

	.map-col h3 {
		margin: 0;
		font-size: 0.78rem;
		font-weight: 650;
		color: var(--ink-muted);
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}

	.map-list {
		list-style: none;
		margin: 0;
		padding: 0.35rem;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: white;
		overflow: auto;
		flex: 1 1 auto;
		min-height: 8rem;
		display: grid;
		gap: 0.35rem;
		align-content: start;
	}

	.map-chip {
		display: grid;
		gap: 0.1rem;
		padding: 0.45rem 0.55rem;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: color-mix(in srgb, var(--accent) 8%, white);
		cursor: grab;
		user-select: none;
	}

	.map-chip.used {
		border-color: color-mix(in srgb, var(--accent) 45%, var(--line));
	}

	.map-chip:active {
		cursor: grabbing;
	}

	.map-empty {
		padding: 0.55rem;
		color: var(--ink-muted);
		font-size: 0.8rem;
	}

	.map-drop {
		display: grid;
		gap: 0.35rem;
		padding: 0.45rem 0.55rem;
		border: 1px dashed color-mix(in srgb, var(--line) 80%, var(--ink-muted));
		border-radius: 8px;
		background: color-mix(in srgb, var(--paper-deep) 25%, white);
		min-height: 3.2rem;
	}

	.map-drop.filled {
		border-style: solid;
		background: white;
	}

	.map-drop.over:not(.filled) {
		border-color: var(--accent);
		background: color-mix(in srgb, var(--accent) 10%, white);
	}

	.drop-target {
		display: flex;
		justify-content: space-between;
		gap: 0.35rem;
		align-items: center;
	}

	.drop-source {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 0.35rem;
		padding: 0.3rem 0.4rem;
		border-radius: 6px;
		background: color-mix(in srgb, var(--accent) 12%, white);
		font-size: 0.8rem;
		font-weight: 600;
	}

	.drop-source span {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.unlink {
		border: 0;
		background: transparent;
		cursor: pointer;
		color: var(--ink-muted);
		font-size: 1rem;
		line-height: 1;
		padding: 0 0.15rem;
	}

	.drop-hint {
		margin: 0;
		font-size: 0.75rem;
		color: var(--ink-muted);
	}

	.band-body label {
		display: grid;
		gap: 0.3rem;
		font-size: 0.82rem;
		color: var(--ink-muted);
	}

	.band-body label.check-row {
		display: flex;
		align-items: center;
		gap: 0.45rem;
		grid-template-columns: none;
	}

	.band-body label.check-row input {
		width: auto;
		margin: 0;
	}

	.band-body textarea.code {
		font-family: ui-monospace, 'Cascadia Code', 'SF Mono', Menlo, monospace;
		font-size: 0.78rem;
		line-height: 1.45;
		white-space: pre;
	}

	.band-body input,
	.band-body select,
	.band-body textarea,
	.tool-panel input,
	.tool-panel textarea {
		border: 1px solid var(--line);
		border-radius: 8px;
		padding: 0.45rem 0.55rem;
		background: white;
		color: var(--ink);
		font: inherit;
		font-size: 0.9rem;
		width: 100%;
		box-sizing: border-box;
		line-height: 1.2;
		flex: none;
	}

	.band-body input,
	.band-body select,
	.tool-panel input {
		height: 2.2rem;
		max-height: 2.2rem;
	}

	.band-body textarea {
		min-height: 6rem;
		resize: vertical;
	}

	.band-body select.compact {
		appearance: auto;
		field-sizing: fixed;
	}

	.read-btn {
		justify-self: start;
		border: 0;
		border-radius: 999px;
		padding: 0.45rem 0.85rem;
		background: var(--accent);
		color: #f7fff9;
		font-weight: 600;
		cursor: pointer;
	}

	.preview {
		margin: 0;
		max-height: 12rem;
		overflow: auto;
		padding: 0.55rem;
		border-radius: 8px;
		border: 1px solid var(--line);
		background: color-mix(in srgb, var(--paper-deep) 40%, white);
		font-size: 0.72rem;
		white-space: pre-wrap;
		word-break: break-word;
	}

	.tools {
		display: grid;
		grid-template-columns: 2.75rem;
		border-left: 1px solid var(--line);
		background: color-mix(in srgb, var(--paper-deep) 35%, var(--surface));
		min-height: 0;
	}

	.tools.open {
		grid-template-columns: 2.75rem minmax(14rem, 17rem);
	}

	.tools.collapsed {
		grid-template-columns: 2.75rem;
	}

	.tool-icons {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 0.35rem;
		padding: 0.55rem 0.35rem;
		border-right: 1px solid transparent;
	}

	.tools.open .tool-icons {
		border-right-color: var(--line);
	}

	.tool-icon {
		position: relative;
		width: 2.1rem;
		height: 2.1rem;
		border: 1px solid transparent;
		border-radius: 10px;
		background: transparent;
		color: var(--ink-muted);
		cursor: pointer;
		display: grid;
		place-items: center;
		padding: 0;
	}

	.tool-icon svg {
		width: 1.15rem;
		height: 1.15rem;
	}

	.tool-icon:hover,
	.tool-icon.active {
		background: #fffdf8;
		border-color: var(--line);
		color: var(--accent);
	}

	.tool-icon .badge {
		position: absolute;
		top: -0.2rem;
		right: -0.25rem;
		min-width: 1rem;
		height: 1rem;
		padding: 0 0.25rem;
		border-radius: 999px;
		background: var(--accent);
		color: #f7fff9;
		font-size: 0.62rem;
		font-weight: 700;
		line-height: 1rem;
		text-align: center;
	}

	.tool-icon .badge.badge-danger {
		background: var(--danger);
	}

	.tool-icon .badge.badge-warn {
		background: #b45309;
	}

	.tool-icon.collapse {
		margin-top: auto;
	}

	.tool-panel {
		min-height: 0;
		overflow: auto;
		padding: 0.95rem 0.9rem;
		display: grid;
		gap: 0.75rem;
		align-content: start;
	}

	.logs-panel,
	.design-panel {
		grid-template-rows: auto minmax(0, 1fr);
		height: 100%;
	}

	.logs-actions .icon-btn:disabled {
		opacity: 1;
		cursor: not-allowed;
		color: color-mix(in srgb, var(--ink-muted) 88%, var(--line));
		border-color: color-mix(in srgb, var(--line) 88%, transparent);
		background: color-mix(in srgb, var(--paper-deep) 45%, var(--surface));
	}

	.design-list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.4rem;
		overflow: auto;
		min-height: 0;
	}

	.design-list li {
		margin: 0;
	}

	.design-item {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		gap: 0.45rem;
		align-items: start;
		width: 100%;
		text-align: left;
		border: 1px solid var(--line);
		border-radius: 10px;
		padding: 0.45rem 0.55rem;
		background: #fffdf8;
		font: inherit;
		color: var(--ink);
		cursor: pointer;
	}

	.design-item.static {
		cursor: default;
	}

	.design-item:not(.static):hover {
		border-color: color-mix(in srgb, var(--accent) 40%, var(--line));
	}

	.design-list li.error .design-item {
		border-color: color-mix(in srgb, var(--danger) 35%, var(--line));
	}

	.design-list li.warning .design-item {
		border-color: color-mix(in srgb, #b45309 35%, var(--line));
	}

	.design-sev {
		display: grid;
		place-items: center;
		width: 1.1rem;
		height: 1.1rem;
		margin-top: 0.1rem;
		color: var(--ink-muted);
	}

	.design-sev svg {
		width: 1.05rem;
		height: 1.05rem;
		display: block;
	}

	.design-list li.error .design-sev {
		color: var(--danger);
	}

	.design-list li.warning .design-sev {
		color: #b45309;
	}

	.design-msg {
		font-size: 0.82rem;
		line-height: 1.35;
	}

	.logs-head {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 0.5rem;
	}

	.logs-actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.3rem;
	}

	.log-list {
		list-style: none;
		margin: 0;
		padding: 0;
		overflow: auto;
		min-height: 0;
		display: grid;
		gap: 0.45rem;
		align-content: start;
	}

	.log-list li {
		display: grid;
		gap: 0.15rem;
		padding: 0.5rem 0.55rem;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: #fffdf8;
		font-size: 0.82rem;
	}

	.log-list li.success {
		border-color: color-mix(in srgb, var(--accent) 40%, var(--line));
	}

	.log-list li.error {
		border-color: color-mix(in srgb, var(--danger) 45%, var(--line));
		background: color-mix(in srgb, var(--danger) 8%, white);
	}

	.log-time {
		font-size: 0.7rem;
		color: var(--ink-muted);
		font-variant-numeric: tabular-nums;
	}

	.log-msg {
		white-space: pre-wrap;
		word-break: break-word;
		color: var(--ink);
	}

	.logs-tabs {
		display: flex;
		gap: 0.25rem;
		margin: 0.35rem 0 0.55rem;
	}

	.logs-tabs button {
		flex: 1;
		border: 1px solid var(--line);
		background: var(--paper);
		border-radius: 8px;
		padding: 0.3rem 0.4rem;
		cursor: pointer;
		font-size: 0.8rem;
		color: inherit;
	}

	.logs-tabs button.active {
		border-color: var(--accent);
		font-weight: 600;
		color: var(--accent-hover);
		background: color-mix(in srgb, var(--accent) 12%, white);
	}

	.live-status {
		display: flex;
		align-items: center;
		gap: 0.4rem;
	}

	.mono {
		font-variant-numeric: tabular-nums;
		font-size: 0.75rem;
	}

	.hist-detail {
		display: flex;
		flex-direction: column;
		gap: 0.45rem;
		min-height: 0;
		overflow: auto;
	}

	.hist-detail-head {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		flex-wrap: wrap;
	}

	.hist-err {
		margin: 0;
		color: var(--danger);
		font-size: 0.82rem;
	}

	.ops-link {
		font-size: 0.8rem;
		margin-left: auto;
	}

	.ghost.compact {
		padding: 0.2rem 0.45rem;
		font-size: 0.78rem;
	}

	.danger-text {
		color: var(--danger);
		border-color: color-mix(in srgb, var(--danger) 40%, var(--line));
	}

	.hist-list .design-item {
		display: flex;
		align-items: center;
		gap: 0.45rem;
	}

	.tool-panel h2 {
		margin: 0;
		font-family: var(--font-display);
		font-size: 1.05rem;
		letter-spacing: -0.02em;
	}

	.tool-panel label {
		display: grid;
		gap: 0.3rem;
		font-size: 0.82rem;
		color: var(--ink-muted);
	}

	.tool-panel textarea {
		resize: vertical;
		min-height: 6rem;
	}
</style>

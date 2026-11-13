<script lang="ts">
	/**
	 * Panneau droit de l'éditeur (retour test 04) : inspecteur du nœud à onglets.
	 * La configuration éditable vit dans le tiroir du bas ; ici on trouve les
	 * méta-informations. Onglets : Variables, Dépendances, Information,
	 * Planification, Logs, Test. Implémentés progressivement (dans l'ordre du
	 * retour) — ce lot : Variables (+ Planification via le panneau existant).
	 */
	import { api } from '$lib/api/client';
	import type { ConnectionInfo } from '$lib/api/types';
	import type { PipelineNode } from '$lib/editor/rete';
	import { t } from '$lib/i18n';
	import { currentWorkspace } from '$lib/stores/context';
	import TriggersPanel from './TriggersPanel.svelte';

	type VarDef = { type?: string; default?: unknown };

	let {
		node,
		onChange,
		breakpoint = false,
		onToggleBreakpoint,
		onRemove,
		onOpenConfig,
		templateId = null,
		templateVars = {},
		onVarsChange,
		onTest
	}: {
		node: PipelineNode;
		onChange: () => void;
		breakpoint?: boolean;
		onToggleBreakpoint?: () => void;
		onRemove: () => void;
		onOpenConfig: () => void;
		templateId?: string | null;
		templateVars?: Record<string, VarDef>;
		onVarsChange?: (next: Record<string, VarDef>) => void;
		/** Lance un test du flux jusqu'à ce nœud (dry-run + verbosité). */
		onTest?: (opts: { rows?: unknown[]; dryRun: boolean; verbosity: number }) => void;
	} = $props();

	type Tab = 'variables' | 'deps' | 'info' | 'schedule' | 'logs' | 'test';
	let tab = $state<Tab>('variables');
	const tabs: { id: Tab; key: string; ready: boolean }[] = [
		{ id: 'variables', key: 'inspect.tab_variables', ready: true },
		{ id: 'deps', key: 'inspect.tab_deps', ready: false },
		{ id: 'info', key: 'inspect.tab_info', ready: false },
		{ id: 'schedule', key: 'inspect.tab_schedule', ready: true },
		{ id: 'logs', key: 'inspect.tab_logs', ready: true },
		{ id: 'test', key: 'inspect.tab_test', ready: true }
	];

	// `node.config` (objet rete) n'est pas réactif → versionner par `rev`.
	let rev = $state(0);
	const cfg = $derived.by((): Record<string, unknown> => {
		void rev;
		return { ...node.config };
	});
	function bump() {
		rev += 1;
		onChange();
	}

	const inKeys = $derived(Object.keys(node.inputs ?? {}));
	const outKeys = $derived(Object.keys(node.outputs ?? {}));

	// Sorties typées : colonnes figées à la détection (config.__schema), sinon
	// les ports de sortie. Répond à « visualiser les variables de sortie typées ».
	type Column = { name: string; type: string };
	const outputColumns = $derived.by((): Column[] => {
		const schema = cfg.__schema as { columns?: Column[] } | undefined;
		if (schema?.columns?.length) {
			const selected = cfg.columns as string[] | undefined;
			return selected ? schema.columns.filter((c) => selected.includes(c.name)) : schema.columns;
		}
		return outKeys.map((k) => ({ name: k, type: '' }));
	});

	// Champs primitifs liables (hors métadonnées __*).
	const VAR_RE = /^\{\{\s*var\.([a-zA-Z0-9_]+)\s*\}\}$/;
	const fields = $derived.by(() =>
		Object.entries(cfg)
			.filter(
				([k, v]) =>
					!k.startsWith('__') &&
					(typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean')
			)
			.map(([key, value]) => {
				const bound = typeof value === 'string' ? value.match(VAR_RE)?.[1] : undefined;
				return { key, value, bound };
			})
	);

	function bindField(key: string, value: unknown) {
		const varName = key.replace(/[^a-zA-Z0-9_]/g, '_');
		onVarsChange?.({
			...templateVars,
			[varName]: { type: typeof value === 'number' ? 'number' : 'text', default: value }
		});
		node.config[key] = `{{var.${varName}}}`;
		bump();
	}
	function unbindField(key: string, varName: string) {
		node.config[key] = templateVars[varName]?.default ?? '';
		bump();
	}

	const isOutput = $derived(!!cfg.__output);
	function toggleOutput() {
		if (cfg.__output) delete node.config.__output;
		else node.config.__output = true;
		bump();
	}

	// Gestion des variables d'entrée du template (fournies à l'appel).
	let newVar = $state('');
	const varList = $derived(Object.entries(templateVars) as [string, VarDef][]);
	function addVar() {
		const name = newVar.trim().replace(/[^a-zA-Z0-9_]/g, '_');
		if (!name || templateVars[name]) return;
		onVarsChange?.({ ...templateVars, [name]: { type: 'text', default: '' } });
		newVar = '';
	}
	function updateVar(name: string, patch: VarDef) {
		onVarsChange?.({ ...templateVars, [name]: { ...templateVars[name], ...patch } });
	}
	function removeVar(name: string) {
		const next = { ...templateVars };
		delete next[name];
		onVarsChange?.(next);
	}

	// --- Onglet Dépendances ---
	interface WsTemplate {
		id: string;
		name: string;
		project_name: string;
	}
	let connections = $state<ConnectionInfo[]>([]);
	let callers = $state<WsTemplate[]>([]);
	let wsTemplates = $state<WsTemplate[]>([]);
	const wsId = $derived($currentWorkspace?.id);

	$effect(() => {
		const ws = wsId;
		if (!ws) return;
		api.get<ConnectionInfo[]>(`/api/workspaces/${ws}/connections`).then(
			(c) => (connections = c),
			() => (connections = [])
		);
		api.get<WsTemplate[]>(`/api/workspaces/${ws}/templates`).then(
			(c) => (wsTemplates = c),
			() => (wsTemplates = [])
		);
	});

	// « Qui appelle ce template » : chargé à l'ouverture de l'onglet Dépendances.
	$effect(() => {
		if (tab === 'deps' && templateId) {
			api.get<WsTemplate[]>(`/api/templates/${templateId}/callers`).then(
				(c) => (callers = c),
				() => (callers = [])
			);
		}
	});

	// Connexion référencée par le nœud (connecteurs).
	const usedConnection = $derived.by(() => {
		const id = cfg.connection_id as string | undefined;
		return id ? (connections.find((c) => c.id === id) ?? null) : null;
	});
	// Sous-template appelé (nœud pipeline/call).
	const calledTemplate = $derived.by(() => {
		if (node.nodeType !== 'pipeline/call') return null;
		const id = cfg.template_id as string | undefined;
		return id ? (wsTemplates.find((t2) => t2.id === id) ?? { id, name: id, project_name: '' }) : null;
	});
	// --- Onglet Information (dates, versions + auteur, hash) ---
	interface VersionMeta {
		version_number: number;
		author_name: string | null;
		created_at: string;
		hash_sha256: string;
		commit_message: string | null;
	}
	interface TplInfo {
		template: { name: string; current_version: number; created_at: string; updated_at: string };
		latest_version: { hash_sha256: string } | null;
	}
	let tplInfo = $state<TplInfo | null>(null);
	let versions = $state<VersionMeta[]>([]);

	$effect(() => {
		if (tab !== 'info' || !templateId) return;
		api.get<TplInfo>(`/api/templates/${templateId}`).then(
			(d) => (tplInfo = d),
			() => (tplInfo = null)
		);
		api.get<{ items: VersionMeta[] }>(`/api/templates/${templateId}/versions?per_page=50`).then(
			(d) => (versions = d.items),
			() => (versions = [])
		);
	});
	// v1 (dernier de la liste triée décroissante) = créateur.
	const creator = $derived(versions.length ? versions[versions.length - 1] : null);
	const fmt = (d: string) => new Date(d).toLocaleString();

	// --- Onglet Logs : logs de la dernière exécution, filtrés sur ce nœud ---
	interface LogLine {
		type: string;
		node_id?: string;
		message?: string;
		level?: number;
		duration_ms?: number;
		rows_out?: number;
		error?: string;
	}
	let nodeLogs = $state<LogLine[]>([]);
	let logsExec = $state<string | null>(null);
	let logsLoading = $state(false);

	$effect(() => {
		if (tab === 'logs' && templateId) loadNodeLogs();
	});
	async function loadNodeLogs() {
		if (!templateId) return;
		logsLoading = true;
		try {
			const execs = await api.get<{ items: { id: string }[] }>(
				`/api/templates/${templateId}/executions?per_page=1`
			);
			const exec = execs.items[0];
			logsExec = exec?.id ?? null;
			if (!exec) {
				nodeLogs = [];
				return;
			}
			const res = await api.get<{ lines: LogLine[] }>(
				`/api/executions/${exec.id}/logs?limit=1000`
			);
			nodeLogs = res.lines.filter(
				(l) => l.node_id === node.id && l.type !== 'data_preview' && l.type !== 'checkpoint'
			);
		} catch {
			nodeLogs = [];
		} finally {
			logsLoading = false;
		}
	}
	function formatLog(l: LogLine): string {
		if (l.type === 'node_started') return '▶ démarré';
		if (l.type === 'node_completed') return `✓ terminé (${l.duration_ms} ms, ${l.rows_out} lignes)`;
		if (l.type === 'node_failed') return `✗ ${l.error}`;
		if (l.type === 'log') return `  ${l.message}`;
		return JSON.stringify(l);
	}
	function logColor(l: LogLine): string {
		if (l.type === 'node_failed') return 'text-red-400';
		if (l.type === 'node_completed') return 'text-emerald-300';
		if (l.type === 'log' && (l.level ?? 3) <= 2) return 'text-amber-300';
		return 'text-zinc-300';
	}
	function downloadNodeLogs() {
		const body = nodeLogs.map((l) => JSON.stringify(l)).join('\n');
		const blob = new Blob([body], { type: 'application/x-ndjson' });
		const url = URL.createObjectURL(blob);
		const a = document.createElement('a');
		a.href = url;
		a.download = `${node.id}-logs.jsonl`;
		a.click();
		URL.revokeObjectURL(url);
	}

	// --- Onglet Test : test connexion, drift de schéma, lancement de test ---
	const connectorConn = $derived((cfg.connection_id as string | undefined) ?? '');
	let testResult = $state<{ ok: boolean; message: string; ms: number } | null>(null);
	let testing = $state(false);
	let drift = $state<{ added: string[]; removed: string[] } | null>(null);

	async function testConnection() {
		if (!wsId || !connectorConn) return;
		testing = true;
		testResult = null;
		drift = null;
		try {
			const res = await api.post<{ ok: boolean; message: string; duration_ms: number }>(
				`/api/workspaces/${wsId}/connections/${connectorConn}/test`
			);
			testResult = { ok: res.ok, message: res.message, ms: res.duration_ms };
			await checkDrift();
		} catch (e) {
			testResult = { ok: false, message: e instanceof Error ? e.message : String(e), ms: 0 };
		} finally {
			testing = false;
		}
	}

	// Compare le schéma figé du nœud aux colonnes réelles (colonnes ajoutées /
	// supprimées en base depuis la création du nœud).
	async function checkDrift() {
		const frozen = cfg.__schema as { table?: string; columns?: { name: string }[] } | undefined;
		if (!wsId || !connectorConn || !frozen?.table || !frozen.columns) return;
		try {
			const res = await api.post<{
				ok: boolean;
				schema: { tables: { name: string; columns: { name: string }[] }[]; views: { name: string; columns: { name: string }[] }[] };
			}>(`/api/workspaces/${wsId}/connections/${connectorConn}/introspect`);
			if (!res.ok) return;
			const all = [...res.schema.tables, ...res.schema.views];
			const live = all.find((tb) => tb.name === frozen.table);
			if (!live) return;
			const liveNames = live.columns.map((c) => c.name);
			const frozenNames = frozen.columns.map((c) => c.name);
			drift = {
				added: liveNames.filter((n) => !frozenNames.includes(n)),
				removed: frozenNames.filter((n) => !liveNames.includes(n))
			};
		} catch {
			/* introspection indisponible : pas de drift affiché */
		}
	}

	// Lancement d'un test du flux (jusqu'à ce nœud).
	let useTestData = $state(false);
	let testRows = $state('[\n  {}\n]');
	let allowWrite = $state(false);
	let testVerbosity = $state(1);
	let testDataError = $state(false);

	function launchTest() {
		testDataError = false;
		let rows: unknown[] | undefined;
		if (useTestData) {
			try {
				const parsed = JSON.parse(testRows);
				if (!Array.isArray(parsed)) throw new Error('tableau attendu');
				rows = parsed;
			} catch {
				testDataError = true;
				return;
			}
		}
		onTest?.({ rows, dryRun: !allowWrite, verbosity: testVerbosity });
	}

	// Variables {{var.x}} utilisées par la config du nœud.
	const usedVariables = $derived.by(() => {
		const re = /\{\{\s*var\.([a-zA-Z0-9_]+)\s*\}\}/g;
		const names = new Set<string>();
		const source = JSON.stringify(cfg);
		let m: RegExpExecArray | null;
		while ((m = re.exec(source)) !== null) names.add(m[1]);
		return [...names];
	});
</script>

<div class="flex w-72 flex-col overflow-hidden border-l border-neutral-200 bg-white">
	<div class="flex items-start justify-between border-b border-neutral-100 p-3">
		<div class="min-w-0">
			<p class="truncate text-sm font-medium">{node.label}</p>
			<p class="truncate font-mono text-xs text-neutral-400">{node.nodeType} · {node.id}</p>
		</div>
		{#if onToggleBreakpoint}
			<button
				class="shrink-0 rounded-lg border px-2 py-1 text-xs transition {breakpoint
					? 'border-red-300 bg-red-50 text-red-700'
					: 'border-neutral-200 text-neutral-500 hover:bg-neutral-50'}"
				title={$t('debug.breakpoint')}
				onclick={onToggleBreakpoint}
			>
				●
			</button>
		{/if}
	</div>

	<!-- Barre d'onglets -->
	<div class="flex flex-wrap gap-0.5 border-b border-neutral-100 px-2 py-1.5">
		{#each tabs as item (item.id)}
			<button
				class="rounded px-1.5 py-0.5 text-xs transition {tab === item.id
					? 'bg-neutral-100 font-medium text-neutral-800'
					: 'text-neutral-400 hover:text-neutral-600'}"
				onclick={() => (tab = item.id)}
			>
				{$t(item.key)}
			</button>
		{/each}
	</div>

	<div class="flex-1 overflow-auto p-3 text-xs">
		<button
			class="mb-3 flex w-full items-center justify-center gap-1 rounded-lg bg-indigo-600 py-1.5 font-medium text-white transition hover:bg-indigo-500"
			onclick={onOpenConfig}
		>
			⚙ {$t('inspect.open_config')}
		</button>

		{#if tab === 'variables'}
			<!-- Variables d'entrée du template -->
			<div>
				<p class="mb-1.5 font-semibold tracking-wide text-neutral-400 uppercase">
					{$t('var.template_vars')}
				</p>
				<div class="space-y-1">
					{#each varList as [name, def] (name)}
						<div class="flex items-center gap-1">
							<span class="w-20 shrink-0 truncate font-mono text-indigo-700" title={name}>{name}</span>
							<select
								value={def.type ?? 'text'}
								onchange={(e) => updateVar(name, { type: e.currentTarget.value })}
								class="shrink-0 rounded border border-neutral-200 px-1 py-0.5"
							>
								<option value="text">text</option>
								<option value="number">number</option>
								<option value="boolean">bool</option>
								<option value="json">json</option>
							</select>
							<input
								type="text"
								value={String(def.default ?? '')}
								placeholder={$t('var.default')}
								onchange={(e) => updateVar(name, { default: e.currentTarget.value })}
								class="min-w-0 flex-1 rounded border border-neutral-200 px-1 py-0.5 font-mono"
							/>
							<button
								class="shrink-0 text-neutral-300 hover:text-red-500"
								onclick={() => removeVar(name)}>✕</button
							>
						</div>
					{:else}
						<p class="text-neutral-300">{$t('var.no_vars')}</p>
					{/each}
					<div class="flex gap-1 pt-1">
						<input
							type="text"
							bind:value={newVar}
							placeholder={$t('var.var_name')}
							onkeydown={(e) => e.key === 'Enter' && addVar()}
							class="min-w-0 flex-1 rounded border border-neutral-300 px-1.5 py-0.5 font-mono"
						/>
						<button
							class="shrink-0 rounded border border-neutral-200 px-2 py-0.5 transition hover:bg-neutral-50"
							onclick={addVar}
						>
							＋ {$t('var.add_var')}
						</button>
					</div>
					<p class="pt-1 text-neutral-400">{$t('var.usage')}</p>
				</div>
			</div>
		{:else if tab === 'deps'}
			<!-- Entrées / sorties typées -->
			<div class="mb-4">
				<p class="mb-1.5 font-semibold tracking-wide text-neutral-400 uppercase">
					{$t('inspect.io')}
				</p>
				<div class="grid grid-cols-2 gap-3">
					<div>
						<p class="mb-1 text-neutral-500">↘ {$t('var.inputs')}</p>
						{#each inKeys as key (key)}
							<span
								class="m-0.5 inline-block rounded bg-neutral-100 px-1.5 py-0.5 font-mono text-neutral-600"
								>{key}</span
							>
						{:else}
							<p class="text-neutral-300">—</p>
						{/each}
					</div>
					<div>
						<p class="mb-1 text-neutral-500">↗ {$t('var.outputs_typed')}</p>
						{#each outputColumns as col (col.name)}
							<span
								class="m-0.5 inline-flex items-center gap-1 rounded bg-neutral-100 px-1.5 py-0.5 font-mono text-neutral-600"
								title={col.type}
							>
								{col.name}{#if col.type}<span class="text-neutral-400">{col.type}</span>{/if}
							</span>
						{:else}
							<p class="text-neutral-300">—</p>
						{/each}
					</div>
				</div>
			</div>

			<!-- Paramètre de sortie -->
			<label class="mb-4 flex items-start gap-2">
				<input type="checkbox" checked={isOutput} onchange={toggleOutput} class="mt-0.5" />
				<span class="text-neutral-600">{$t('var.output_param')}</span>
			</label>

			<!-- Champs : constante ↔ variable d'entrée -->
			<div class="mb-4">
				<p class="mb-1.5 font-semibold tracking-wide text-neutral-400 uppercase">
					{$t('var.fields')}
				</p>
				<div class="space-y-1">
					{#each fields as field (field.key)}
						<div class="flex items-center gap-1.5">
							<span class="w-20 shrink-0 truncate font-mono text-neutral-500" title={field.key}>
								{field.key}
							</span>
							{#if field.bound}
								<span class="min-w-0 flex-1 truncate rounded bg-indigo-50 px-1.5 py-0.5 text-indigo-700">
									{'{{'}var.{field.bound}{'}}'}
								</span>
								<button
									class="shrink-0 text-neutral-400 hover:text-neutral-700"
									onclick={() => unbindField(field.key, field.bound ?? '')}
								>
									{$t('var.as_constant')}
								</button>
							{:else}
								<span class="min-w-0 flex-1 truncate font-mono text-neutral-600">
									{String(field.value)}
								</span>
								<button
									class="shrink-0 text-indigo-600 hover:underline"
									onclick={() => bindField(field.key, field.value)}
								>
									{$t('var.as_variable')}
								</button>
							{/if}
						</div>
					{:else}
						<p class="text-neutral-300">{$t('var.no_fields')}</p>
					{/each}
				</div>
			</div>

			<!-- Ce nœud dépend de … -->
			<div class="mb-4">
				<p class="mb-1.5 font-semibold tracking-wide text-neutral-400 uppercase">
					{$t('deps.depends_on')}
				</p>
				<ul class="space-y-1">
					{#if usedConnection}
						<li class="flex items-center gap-1.5">
							<span class="text-neutral-400">🔌</span>
							<span class="min-w-0 flex-1 truncate">{usedConnection.name}</span>
							<span class="shrink-0 font-mono text-neutral-400">{usedConnection.connector_type}</span>
						</li>
					{/if}
					{#if calledTemplate}
						<li class="flex items-center gap-1.5">
							<span class="text-neutral-400">📄</span>
							<span class="min-w-0 flex-1 truncate">
								{calledTemplate.project_name ? `${calledTemplate.project_name} / ` : ''}{calledTemplate.name}
							</span>
						</li>
					{/if}
					{#each usedVariables as v (v)}
						<li class="flex items-center gap-1.5">
							<span class="text-neutral-400">🔤</span>
							<span class="font-mono text-indigo-700">{'{{'}var.{v}{'}}'}</span>
						</li>
					{/each}
					{#if !usedConnection && !calledTemplate && usedVariables.length === 0}
						<li class="text-neutral-300">{$t('deps.none')}</li>
					{/if}
				</ul>
			</div>

			<!-- … et qui dépend de ce template -->
			<div>
				<p class="mb-1.5 font-semibold tracking-wide text-neutral-400 uppercase">
					{$t('deps.called_by')}
				</p>
				<ul class="space-y-1">
					{#each callers as c (c.id)}
						<li class="flex items-center gap-1.5">
							<span class="text-neutral-400">↳</span>
							<span class="min-w-0 flex-1 truncate">
								{c.project_name ? `${c.project_name} / ` : ''}{c.name}
							</span>
						</li>
					{:else}
						<li class="text-neutral-300">{$t('deps.not_called')}</li>
					{/each}
				</ul>
			</div>
		{:else if tab === 'info'}
			{#if tplInfo}
				<dl class="mb-4 space-y-2">
					<div>
						<dt class="text-neutral-400">{$t('info.created')}</dt>
						<dd>
							{fmt(tplInfo.template.created_at)}
							{#if creator?.author_name}<span class="text-neutral-400"
									>· {creator.author_name}</span
								>{/if}
						</dd>
					</div>
					<div>
						<dt class="text-neutral-400">{$t('info.modified')}</dt>
						<dd>{fmt(tplInfo.template.updated_at)}</dd>
					</div>
					<div>
						<dt class="text-neutral-400">{$t('info.current_version')}</dt>
						<dd>v{tplInfo.template.current_version}</dd>
					</div>
					{#if tplInfo.latest_version}
						<div>
							<dt class="text-neutral-400">{$t('info.hash')}</dt>
							<dd class="font-mono break-all text-neutral-500">
								{tplInfo.latest_version.hash_sha256.slice(0, 24)}…
							</dd>
						</div>
					{/if}
				</dl>
				<p class="mb-1.5 font-semibold tracking-wide text-neutral-400 uppercase">
					{$t('info.history')}
				</p>
				<ul class="space-y-1.5">
					{#each versions as v (v.version_number)}
						<li class="rounded border border-neutral-100 p-1.5">
							<div class="flex items-center justify-between">
								<span class="font-medium">v{v.version_number}</span>
								<span class="text-neutral-400">{fmt(v.created_at)}</span>
							</div>
							<p class="text-neutral-500">
								{v.author_name ?? '—'}
								{#if v.commit_message}<span class="text-neutral-400">· {v.commit_message}</span>{/if}
							</p>
							<p class="font-mono text-neutral-400">{v.hash_sha256.slice(0, 16)}</p>
						</li>
					{:else}
						<li class="text-neutral-300">{$t('info.no_versions')}</li>
					{/each}
				</ul>
			{:else}
				<p class="py-8 text-center text-neutral-400">…</p>
			{/if}
		{:else if tab === 'logs'}
			<div class="mb-2 flex items-center gap-2">
				<button
					class="rounded border border-neutral-200 px-2 py-0.5 transition hover:bg-neutral-50"
					onclick={loadNodeLogs}>↻ {$t('logs.refresh')}</button
				>
				<button
					class="rounded border border-neutral-200 px-2 py-0.5 transition hover:bg-neutral-50 disabled:opacity-40"
					disabled={nodeLogs.length === 0}
					onclick={downloadNodeLogs}>⬇ {$t('logs.download')}</button
				>
				{#if logsExec}
					<span class="ml-auto font-mono text-neutral-400">{logsExec.slice(0, 8)}</span>
				{/if}
			</div>
			{#if logsLoading}
				<p class="py-4 text-center text-neutral-400">…</p>
			{:else if nodeLogs.length === 0}
				<p class="py-4 text-center text-neutral-400">{$t('logs.none')}</p>
			{:else}
				<div class="overflow-auto rounded-lg bg-zinc-900 p-2 font-mono text-xs leading-relaxed">
					{#each nodeLogs as line, i (i)}
						<p class="px-1 {logColor(line)}">{formatLog(line)}</p>
					{/each}
				</div>
			{/if}
		{:else if tab === 'test'}
			<!-- Test de la connexion (connecteurs) : joignabilité + drift de schéma -->
			{#if connectorConn}
				<section class="space-y-2">
					<p class="font-medium text-neutral-600">{$t('test.connection')}</p>
					<button
						class="w-full rounded-lg border border-neutral-200 py-1.5 transition hover:bg-neutral-50 disabled:opacity-40"
						disabled={testing}
						onclick={testConnection}
					>
						{testing ? '…' : `🔌 ${$t('test.run_connection')}`}
					</button>
					{#if testResult}
						<p
							class="rounded-lg px-2 py-1.5 {testResult.ok
								? 'bg-emerald-50 text-emerald-700'
								: 'bg-red-50 text-red-700'}"
						>
							{testResult.ok ? '✓' : '✗'}
							{testResult.message}
							{#if testResult.ok}<span class="text-neutral-400">· {testResult.ms} ms</span>{/if}
						</p>
					{/if}
					{#if drift}
						{#if drift.added.length === 0 && drift.removed.length === 0}
							<p class="text-emerald-600">✓ {$t('test.schema_ok')}</p>
						{:else}
							<div class="rounded-lg bg-amber-50 px-2 py-1.5 text-amber-800">
								{#if drift.added.length}
									<p>+ {$t('test.cols_added')} : {drift.added.join(', ')}</p>
								{/if}
								{#if drift.removed.length}
									<p>− {$t('test.cols_removed')} : {drift.removed.join(', ')}</p>
								{/if}
							</div>
						{/if}
					{/if}
				</section>
				<hr class="my-3 border-neutral-100" />
			{/if}

			<!-- Lancement d'un test du flux jusqu'à ce nœud -->
			<section class="space-y-2">
				<p class="font-medium text-neutral-600">{$t('test.run_flow')}</p>
				<label class="flex items-center gap-2">
					<input type="checkbox" bind:checked={useTestData} />
					{$t('test.use_test_data')}
				</label>
				{#if useTestData}
					<textarea
						rows="4"
						spellcheck="false"
						bind:value={testRows}
						class="w-full rounded-lg border px-2 py-1.5 font-mono {testDataError
							? 'border-red-300'
							: 'border-neutral-200'}"
					></textarea>
					{#if testDataError}<p class="text-red-600">{$t('test.invalid_json')}</p>{/if}
				{:else}
					<p class="text-neutral-400">{$t('test.real_data_hint')}</p>
				{/if}
				<label class="flex items-center gap-2">
					<input type="checkbox" bind:checked={allowWrite} />
					{$t('test.allow_write')}
				</label>
				{#if !allowWrite}
					<p class="text-neutral-400">{$t('test.dry_run_hint')}</p>
				{/if}
				<label class="block">
					<span class="mb-1 block text-neutral-600">{$t('test.verbosity')}</span>
					<select
						bind:value={testVerbosity}
						class="w-full rounded-lg border border-neutral-200 px-2 py-1.5"
					>
						<option value={0}>{$t('test.verb_0')}</option>
						<option value={1}>{$t('test.verb_1')}</option>
						<option value={2}>{$t('test.verb_2')}</option>
					</select>
				</label>
				<button
					class="w-full rounded-lg bg-indigo-600 py-1.5 font-medium text-white transition hover:bg-indigo-500"
					onclick={launchTest}
				>
					▶ {$t('test.launch')}
				</button>
			</section>
		{:else if tab === 'schedule'}
			{#if templateId}
				<TriggersPanel {templateId} />
			{/if}
		{:else}
			<p class="py-8 text-center text-neutral-400">{$t('inspect.soon')}</p>
		{/if}
	</div>

	<div class="border-t border-neutral-100 p-3">
		<button
			class="w-full rounded-lg border border-red-200 py-1.5 text-xs text-red-600 transition hover:bg-red-50"
			onclick={onRemove}
		>
			{$t('inspect.remove')}
		</button>
	</div>
</div>

<script lang="ts">
	/**
	 * Explorateur de logs (retour test 05) : arborescence projets → pipelines
	 * → exécutions à gauche, détail de l'exécution choisie à droite (un nœud =
	 * une branche dépliable : entrée, logs, sortie, métriques). Temps réel si
	 * l'exécution tourne encore.
	 *
	 * Liens entrants : ?template=<id> (bouton « Logs » du Studio) ou
	 * ?execution=<id> (lien direct sur une exécution).
	 */
	import { onDestroy } from 'svelte';
	import { page as pageState } from '$app/state';

	import { api } from '$lib/api/client';
	import type { LogLine, LogsResponse, Page } from '$lib/api/types';
	import { nodeDefOrFallback, summarizeConfig } from '$lib/editor/catalog';
	import { t } from '$lib/i18n';
	import { statusLabel } from '$lib/labels';
	import { currentWorkspace } from '$lib/stores/context';

	interface WsTemplate {
		id: string;
		name: string;
		project_id: string;
		project_name: string;
	}
	interface TemplateNodeLite {
		id: string;
		type: string;
		config?: Record<string, unknown>;
	}
	interface TemplateExecution {
		id: string;
		template_id: string;
		version_number: number | null;
		trigger_type: string;
		status: string;
		duration_ms: number | null;
		created_at: string;
	}

	let templates = $state<WsTemplate[]>([]);
	let execsOf = $state<Record<string, TemplateExecution[]>>({});
	let openProjects = $state<Set<string>>(new Set());
	let openTemplates = $state<Set<string>>(new Set());
	let selectedId = $state('');
	let selectedTemplate = $state('');
	let lines = $state<LogLine[]>([]);
	let execStatus = $state('');
	/** id de nœud → nom lisible + ressource visée (retour test : logs parlants). */
	let nodeNames = $state<Record<string, { label: string; summary: string }>>({});
	let loadedGraphFor = '';
	let error = $state<string | null>(null);
	let timer: ReturnType<typeof setInterval> | null = null;
	/** Les paramètres d'URL ne sont appliqués qu'une fois. */
	let urlApplied = false;

	const wsId = $derived($currentWorkspace?.id);

	/** Pipelines groupés par projet, dans l'ordre alphabétique. */
	const projects = $derived.by((): { id: string; name: string; items: WsTemplate[] }[] => {
		const map = new Map<string, { id: string; name: string; items: WsTemplate[] }>();
		for (const tpl of templates) {
			let entry = map.get(tpl.project_id);
			if (!entry) {
				entry = { id: tpl.project_id, name: tpl.project_name, items: [] };
				map.set(tpl.project_id, entry);
			}
			entry.items.push(tpl);
		}
		const list = [...map.values()];
		list.sort((a, b) => a.name.localeCompare(b.name));
		for (const p of list) p.items.sort((a, b) => a.name.localeCompare(b.name));
		return list;
	});

	async function loadTemplates(ws: string) {
		try {
			templates = await api.get<WsTemplate[]>(`/api/workspaces/${ws}/templates`);
			await applyUrl();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	/** Charge (ou recharge) les exécutions d'un pipeline. */
	async function loadExecutions(templateId: string): Promise<TemplateExecution[]> {
		try {
			const res = await api.get<Page<TemplateExecution>>(
				`/api/templates/${templateId}/executions?per_page=25`
			);
			execsOf = { ...execsOf, [templateId]: res.items };
			return res.items;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
			return [];
		}
	}

	function toggleProject(id: string) {
		const next = new Set(openProjects);
		if (next.has(id)) next.delete(id);
		else next.add(id);
		openProjects = next;
	}

	async function toggleTemplate(id: string) {
		const next = new Set(openTemplates);
		if (next.has(id)) {
			next.delete(id);
		} else {
			next.add(id);
			if (!execsOf[id]) await loadExecutions(id);
		}
		openTemplates = next;
	}

	/** Déplie jusqu'au pipeline demandé et sélectionne une exécution. */
	async function reveal(templateId: string, executionId?: string) {
		const tpl = templates.find((x) => x.id === templateId);
		if (tpl) openProjects = new Set([...openProjects, tpl.project_id]);
		openTemplates = new Set([...openTemplates, templateId]);
		selectedTemplate = templateId;
		const items = execsOf[templateId] ?? (await loadExecutions(templateId));
		const wanted =
			executionId && items.some((e) => e.id === executionId) ? executionId : items[0]?.id;
		if (wanted) selectedId = wanted;
	}

	/** ?template= / ?execution= — appliqués une seule fois, au 1er chargement. */
	async function applyUrl() {
		if (urlApplied || templates.length === 0) return;
		urlApplied = true;
		const wantedTemplate = pageState.url.searchParams.get('template');
		const wantedExec = pageState.url.searchParams.get('execution');
		if (wantedTemplate) {
			await reveal(wantedTemplate, wantedExec ?? undefined);
			return;
		}
		if (wantedExec) {
			try {
				const exec = await api.get<{ template_id: string }>(`/api/executions/${wantedExec}`);
				await reveal(exec.template_id, wantedExec);
			} catch {
				/* exécution introuvable : arborescence simplement repliée */
			}
		}
	}

	function pickExecution(templateId: string, executionId: string) {
		selectedTemplate = templateId;
		selectedId = executionId;
	}

	/**
	 * Un log ne transporte que l'id technique du nœud (« postgresql_mrtguy0k ») :
	 * on charge la version exécutée du template pour afficher son vrai nom et la
	 * ressource visée. Échec silencieux → on retombe sur les ids.
	 */
	async function loadNodeNames(templateId: string, version: number | null) {
		const key = `${templateId}@${version}`;
		if (!version || loadedGraphFor === key) return;
		loadedGraphFor = key;
		try {
			const res = await api.get<{ content: { nodes?: TemplateNodeLite[] } }>(
				`/api/templates/${templateId}/versions/${version}`
			);
			const names: Record<string, { label: string; summary: string }> = {};
			for (const node of res.content?.nodes ?? []) {
				const config = node.config ?? {};
				names[node.id] = {
					label: nodeDefOrFallback(node.type).label,
					summary: summarizeConfig(node.type, config)
				};
			}
			nodeNames = names;
		} catch {
			nodeNames = {};
		}
	}

	async function loadLogs(id: string) {
		try {
			const [exec, res] = await Promise.all([
				api.get<{ status: string; template_id: string; version_number: number | null }>(
					`/api/executions/${id}`
				),
				api.get<LogsResponse>(`/api/executions/${id}/logs?limit=1000`)
			]);
			execStatus = exec.status;
			loadNodeNames(exec.template_id, exec.version_number);
			lines = res.lines;
			if (!['running', 'queued'].includes(execStatus)) stopPolling();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	function stopPolling() {
		if (timer) clearInterval(timer);
		timer = null;
	}

	$effect(() => {
		if (wsId) loadTemplates(wsId);
	});

	// (Re)charge les logs quand l'exécution sélectionnée change + poll si vivante.
	$effect(() => {
		const id = selectedId;
		stopPolling();
		lines = [];
		nodeNames = {};
		loadedGraphFor = '';
		if (!id) return;
		loadLogs(id);
		timer = setInterval(() => loadLogs(id), 2000);
	});

	onDestroy(stopPolling);

	// --- Construction de l'arbre : un nœud = une branche ---
	interface NodeTree {
		id: string;
		status: 'running' | 'success' | 'failed';
		ms?: number;
		rows?: number;
		bytes?: number;
		error?: string;
		inputRows?: number;
		outColumns?: string[];
		outRows?: number;
		logs: string[];
	}

	const tree = $derived.by((): NodeTree[] => {
		const nodes = new Map<string, NodeTree>();
		const ensure = (id: string): NodeTree => {
			let n = nodes.get(id);
			if (!n) {
				n = { id, status: 'running', logs: [] };
				nodes.set(id, n);
			}
			return n;
		};
		for (const line of lines) {
			const rawId = typeof line.node_id === 'string' ? line.node_id : '';
			// Capture d'entrée « <id>::input » (verbosité / test).
			if (line.type === 'data_preview' && rawId.endsWith('::input')) {
				const base = rawId.slice(0, -'::input'.length);
				ensure(base).inputRows = Array.isArray(line.rows) ? line.rows.length : 0;
				continue;
			}
			if (!rawId) continue;
			const n = ensure(rawId);
			if (line.type === 'node_started') n.status = n.status === 'success' ? n.status : 'running';
			else if (line.type === 'node_completed') {
				n.status = 'success';
				if (typeof line.duration_ms === 'number') n.ms = line.duration_ms;
				if (typeof line.rows_out === 'number') n.rows = line.rows_out;
				if (typeof line.bytes_out === 'number') n.bytes = line.bytes_out;
			} else if (line.type === 'node_failed') {
				n.status = 'failed';
				if (typeof line.error === 'string') n.error = line.error;
			} else if (line.type === 'log' && typeof line.message === 'string') {
				n.logs.push(line.message);
			} else if (line.type === 'data_preview') {
				n.outRows = Array.isArray(line.rows) ? line.rows.length : 0;
				n.outColumns = Array.isArray(line.columns) ? (line.columns as string[]) : [];
			}
		}
		return [...nodes.values()];
	});

	const pipelineLine = $derived(
		lines.find((l) => l.type === 'pipeline_completed' || l.type === 'pipeline_failed') ?? null
	);

	/** Pastille d'état dans l'arborescence. */
	const EXEC_COLOR: Record<string, string> = {
		success: 'text-emerald-500',
		error: 'text-red-500',
		running: 'text-blue-500',
		queued: 'text-blue-400',
		cancelled: 'text-neutral-400'
	};

	const ICON = { running: '▶', success: '✓', failed: '✗' } as const;
	const COLOR = {
		running: 'text-blue-600',
		success: 'text-emerald-600',
		failed: 'text-red-600'
	} as const;
</script>

<div class="mx-auto max-w-6xl space-y-4">
	<div>
		<h1 class="text-xl font-semibold">{$t('nav.logs')}</h1>
		<p class="mt-0.5 text-sm text-neutral-500">{$t('opslogs.subtitle')}</p>
	</div>

	{#if error}
		<p class="rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p>
	{/if}

	<div class="flex items-start gap-4">
		<!-- Arborescence projets → pipelines → exécutions (retour test 05) -->
		<aside
			class="max-h-[70vh] w-72 shrink-0 overflow-auto rounded-xl border border-neutral-200 bg-white p-2 text-sm"
		>
			{#each projects as project (project.id)}
				<div class="mb-0.5">
					<button
						class="flex w-full items-center gap-1.5 rounded px-1.5 py-1 text-left hover:bg-neutral-50"
						onclick={() => toggleProject(project.id)}
					>
						<span class="w-3 text-neutral-400">{openProjects.has(project.id) ? '▾' : '▸'}</span>
						<span class="min-w-0 flex-1 truncate font-medium">{project.name}</span>
						<span class="text-xs text-neutral-400">{project.items.length}</span>
					</button>
					{#if openProjects.has(project.id)}
						<ul class="ml-3 border-l border-neutral-100 pl-2">
							{#each project.items as tpl (tpl.id)}
								<li>
									<button
										class="flex w-full items-center gap-1.5 rounded px-1.5 py-1 text-left hover:bg-neutral-50 {selectedTemplate ===
										tpl.id
											? 'text-indigo-700'
											: ''}"
										onclick={() => toggleTemplate(tpl.id)}
									>
										<span class="w-3 text-neutral-400">{openTemplates.has(tpl.id) ? '▾' : '▸'}</span
										>
										<span class="min-w-0 flex-1 truncate">{tpl.name}</span>
									</button>
									{#if openTemplates.has(tpl.id)}
										<ul class="ml-3 border-l border-neutral-100 pl-2">
											{#each execsOf[tpl.id] ?? [] as exec (exec.id)}
												<li>
													<button
														class="flex w-full items-center gap-1.5 rounded px-1.5 py-0.5 text-left text-xs hover:bg-neutral-50 {selectedId ===
														exec.id
															? 'bg-indigo-50 font-medium text-indigo-700'
															: 'text-neutral-500'}"
														onclick={() => pickExecution(tpl.id, exec.id)}
													>
														<span class={EXEC_COLOR[exec.status] ?? 'text-neutral-400'}>●</span>
														<span class="min-w-0 flex-1 truncate">
															{new Date(exec.created_at).toLocaleString()}
														</span>
													</button>
												</li>
											{:else}
												<li class="px-1.5 py-1 text-xs text-neutral-400">
													{$t('opslogs.no_exec')}
												</li>
											{/each}
										</ul>
									{/if}
								</li>
							{/each}
						</ul>
					{/if}
				</div>
			{:else}
				<p class="px-2 py-4 text-center text-xs text-neutral-400">{$t('opslogs.no_pipeline')}</p>
			{/each}
		</aside>

		<div class="min-w-0 flex-1 space-y-4">
			{#if selectedId}
				<div class="rounded-xl border border-neutral-200 bg-white p-3 font-mono text-sm">
					<!-- Racine : l'exécution -->
					<div class="mb-1 flex items-center gap-2">
						{#if ['running', 'queued'].includes(execStatus)}
							<span class="inline-block h-2 w-2 animate-pulse rounded-full bg-blue-500"></span>
						{/if}
						<span class="font-semibold">{$t('opslogs.execution')}</span>
						<span class="text-neutral-400">· {statusLabel($t, execStatus)}</span>
					</div>

					{#if tree.length === 0}
						<p class="py-4 text-neutral-400">{$t('opslogs.empty')}</p>
					{:else}
						<ul class="space-y-0.5">
							{#each tree as node (node.id)}
								<li>
									<details class="group">
										<summary
											class="flex cursor-pointer items-center gap-2 rounded px-1 py-0.5 hover:bg-neutral-50"
										>
											<span class="text-neutral-400 group-open:rotate-90">▸</span>
											<span class="{COLOR[node.status]} w-3">{ICON[node.status]}</span>
											<span class="min-w-0 flex-1 truncate">
												{nodeNames[node.id]?.label ?? node.id}
												{#if nodeNames[node.id]?.summary}
													<span class="text-neutral-400">· {nodeNames[node.id].summary}</span>
												{/if}
											</span>
											<span class="shrink-0 font-mono text-xs text-neutral-300" title={node.id}>
												{node.id}
											</span>
											{#if node.status === 'success'}
												<span class="text-neutral-400"
													>{node.rows ?? '—'} lig · {node.ms ?? '—'} ms</span
												>
											{:else if node.status === 'failed'}
												<span class="max-w-56 truncate text-red-600" title={node.error}
													>{node.error}</span
												>
											{/if}
										</summary>
										<!-- Détail du nœud, façon arborescence -->
										<ul class="ml-6 border-l border-neutral-100 pl-3 text-xs text-neutral-600">
											{#if node.inputRows !== undefined}
												<li class="py-0.5">
													▸ {$t('opslogs.input')} : {node.inputRows}
													{$t('opslogs.rows')}
												</li>
											{/if}
											{#if node.logs.length}
												<li class="py-0.5">
													▸ {$t('opslogs.messages')} ({node.logs.length})
													<ul class="ml-4 border-l border-neutral-100 pl-3 text-neutral-500">
														{#each node.logs as msg, i (i)}
															<li class="py-0.5">{msg}</li>
														{/each}
													</ul>
												</li>
											{/if}
											{#if node.status === 'success'}
												<li class="py-0.5">
													▸ {$t('opslogs.output')} : {node.rows ?? '—'}
													{$t('opslogs.rows')}
													{#if node.outColumns?.length}
														<span class="text-neutral-400">· [{node.outColumns.join(', ')}]</span>
													{/if}
												</li>
												<li class="py-0.5 text-neutral-400">
													▸ {$t('opslogs.metrics')} : {node.ms ?? '—'} ms · {node.bytes ?? '—'} o
												</li>
											{/if}
											{#if node.error}
												<li class="py-0.5 text-red-600">▸ {$t('opslogs.error')} : {node.error}</li>
											{/if}
										</ul>
									</details>
								</li>
							{/each}
						</ul>

						{#if pipelineLine}
							<p
								class="mt-2 border-t border-neutral-100 pt-2 {pipelineLine.type ===
								'pipeline_failed'
									? 'text-red-600'
									: 'text-emerald-600'}"
							>
								{#if pipelineLine.type === 'pipeline_completed'}
									✓ {$t('opslogs.done')} · {pipelineLine.rows_processed}
									{$t('opslogs.rows')} · {pipelineLine.duration_ms}
									ms
								{:else}
									<!-- Échec : dire QUEL nœud a lâché, pas seulement le message -->
									✗ {#if typeof pipelineLine.failed_node_id === 'string'}
										<span class="font-medium">
											{nodeNames[pipelineLine.failed_node_id]?.label ?? pipelineLine.failed_node_id}
										</span>
										·
									{/if}
									{pipelineLine.error}
								{/if}
							</p>
						{/if}
					{/if}
				</div>
			{:else}
				<p
					class="rounded-xl border border-dashed border-neutral-300 p-8 text-center text-sm text-neutral-400"
				>
					{$t('opslogs.pick_hint')}
				</p>
			{/if}
		</div>
	</div>
</div>

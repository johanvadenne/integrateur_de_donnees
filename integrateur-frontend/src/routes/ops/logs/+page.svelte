<script lang="ts">
	/**
	 * Explorateur de logs en arborescence (retour test 04) : on choisit une
	 * exécution, et chaque nœud exécuté devient une branche dépliable —
	 * entrée, logs, sortie (colonnes), métriques. Temps réel si l'exécution
	 * tourne encore.
	 */
	import { onDestroy } from 'svelte';
	import { page as pageState } from '$app/state';

	import { api } from '$lib/api/client';
	import type { LogLine, LogsResponse, Page } from '$lib/api/types';
	import { t } from '$lib/i18n';
	import { currentWorkspace } from '$lib/stores/context';

	interface WorkspaceExecution {
		id: string;
		template_name: string;
		version_number: number | null;
		trigger_type: string;
		status: string;
		duration_ms: number | null;
		created_at: string;
	}

	let executions = $state<WorkspaceExecution[]>([]);
	let selectedId = $state('');
	let lines = $state<LogLine[]>([]);
	let execStatus = $state('');
	let error = $state<string | null>(null);
	let timer: ReturnType<typeof setInterval> | null = null;

	const wsId = $derived($currentWorkspace?.id);

	async function loadExecutions(ws: string) {
		try {
			const res = await api.get<Page<WorkspaceExecution>>(
				`/api/workspaces/${ws}/executions?per_page=50`
			);
			executions = res.items;
			// Présélection : ?execution=… (lien depuis le studio), sinon la dernière.
			const wanted = pageState.url.searchParams.get('execution');
			if (wanted && executions.some((e) => e.id === wanted)) selectedId = wanted;
			else if (!selectedId && executions.length) selectedId = executions[0].id;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	async function loadLogs(id: string) {
		try {
			const [exec, res] = await Promise.all([
				api.get<{ status: string }>(`/api/executions/${id}`),
				api.get<LogsResponse>(`/api/executions/${id}/logs?limit=1000`)
			]);
			execStatus = exec.status;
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
		if (wsId) loadExecutions(wsId);
	});

	// (Re)charge les logs quand l'exécution sélectionnée change + poll si vivante.
	$effect(() => {
		const id = selectedId;
		stopPolling();
		lines = [];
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

	const ICON = { running: '▶', success: '✓', failed: '✗' } as const;
	const COLOR = {
		running: 'text-blue-600',
		success: 'text-emerald-600',
		failed: 'text-red-600'
	} as const;
</script>

<div class="mx-auto max-w-4xl space-y-4">
	<div class="flex flex-wrap items-center justify-between gap-3">
		<div>
			<h1 class="text-xl font-semibold">{$t('nav.logs')}</h1>
			<p class="mt-0.5 text-sm text-neutral-500">{$t('opslogs.subtitle')}</p>
		</div>
		<select
			bind:value={selectedId}
			class="max-w-full rounded-lg border border-neutral-300 px-2 py-1.5 text-sm"
		>
			{#if executions.length === 0}
				<option value="">{$t('opslogs.no_exec')}</option>
			{/if}
			{#each executions as e (e.id)}
				<option value={e.id}>
					{e.template_name} · {e.status} · {new Date(e.created_at).toLocaleString()}
				</option>
			{/each}
		</select>
	</div>

	{#if error}
		<p class="rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p>
	{/if}

	{#if selectedId}
		<div class="rounded-xl border border-neutral-200 bg-white p-3 font-mono text-sm">
			<!-- Racine : l'exécution -->
			<div class="mb-1 flex items-center gap-2">
				{#if ['running', 'queued'].includes(execStatus)}
					<span class="inline-block h-2 w-2 animate-pulse rounded-full bg-blue-500"></span>
				{/if}
				<span class="font-semibold">{$t('opslogs.execution')}</span>
				<span class="text-neutral-400">· {execStatus}</span>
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
									<span class="flex-1 truncate">{node.id}</span>
									{#if node.status === 'success'}
										<span class="text-neutral-400">{node.rows ?? '—'} lig · {node.ms ?? '—'} ms</span>
									{:else if node.status === 'failed'}
										<span class="max-w-56 truncate text-red-600" title={node.error}>{node.error}</span>
									{/if}
								</summary>
								<!-- Détail du nœud, façon arborescence -->
								<ul class="ml-6 border-l border-neutral-100 pl-3 text-xs text-neutral-600">
									{#if node.inputRows !== undefined}
										<li class="py-0.5">▸ {$t('opslogs.input')} : {node.inputRows} {$t('opslogs.rows')}</li>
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
											▸ {$t('opslogs.output')} : {node.rows ?? '—'} {$t('opslogs.rows')}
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
						class="mt-2 border-t border-neutral-100 pt-2 {pipelineLine.type === 'pipeline_failed'
							? 'text-red-600'
							: 'text-emerald-600'}"
					>
						{#if pipelineLine.type === 'pipeline_completed'}
							✓ {$t('opslogs.done')} · {pipelineLine.rows_processed} {$t('opslogs.rows')} · {pipelineLine.duration_ms}
							ms
						{:else}
							✗ {pipelineLine.error}
						{/if}
					</p>
				{/if}
			{/if}
		</div>
	{/if}
</div>

<script lang="ts">
	/** Historique des exécutions : liste auto-rafraîchie + drawer de détail sur place. */
	import { onDestroy, onMount } from 'svelte';
	import { goto } from '$app/navigation';

	import { api } from '$lib/api/client';
	import type { LogLine, LogsResponse, Page } from '$lib/api/types';
	import { t } from '$lib/i18n';
	import { statusLabel, triggerLabel } from '$lib/labels';
	import { currentWorkspace } from '$lib/stores/context';
	import { toast } from '$lib/stores/toast';

	interface WorkspaceExecution {
		id: string;
		template_id: string;
		template_name: string;
		version_number: number | null;
		trigger_type: string;
		mode: string;
		status: string;
		duration_ms: number | null;
		rows_processed: number | null;
		error_message: string | null;
		created_at: string;
	}

	let items = $state<WorkspaceExecution[]>([]);
	let total = $state(0);
	let page = $state(1);
	let status = $state('');
	let triggerType = $state('');
	/** Filtre par pipeline (audit UX) — appliqué côté client sur la page courante. */
	let templateFilter = $state('');

	/** Pipelines présents dans la page courante, pour alimenter le filtre. */
	const pipelineNames = $derived([...new Set(items.map((e) => e.template_name))].sort());
	const visibleItems = $derived(
		templateFilter ? items.filter((e) => e.template_name === templateFilter) : items
	);
	let error = $state<string | null>(null);

	// Drawer de détail (ouvert sur place, sans quitter la supervision)
	let selected = $state<WorkspaceExecution | null>(null);
	let detailLogs = $state<LogLine[]>([]);

	let listTimer: ReturnType<typeof setInterval> | null = null;
	let detailTimer: ReturnType<typeof setInterval> | null = null;

	const perPage = 25;

	async function load() {
		const ws = $currentWorkspace;
		if (!ws) return;
		error = null;
		try {
			const params = new URLSearchParams({ page: String(page), per_page: String(perPage) });
			if (status) params.set('status', status);
			if (triggerType) params.set('trigger_type', triggerType);
			const result = await api.get<Page<WorkspaceExecution>>(
				`/api/workspaces/${ws.id}/executions?${params}`
			);
			items = result.items;
			total = result.total;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	$effect(() => {
		// recharge quand le workspace ou les filtres changent
		void $currentWorkspace;
		void status;
		void triggerType;
		void page;
		load();
	});

	onMount(() => {
		listTimer = setInterval(load, 3000); // supervision temps réel (retour test 04)
	});

	// Exécutions vivantes (en cours / en file) — indicateur temps réel.
	const liveCount = $derived(
		items.filter((e) => e.status === 'running' || e.status === 'queued').length
	);
	onDestroy(() => {
		if (listTimer) clearInterval(listTimer);
		if (detailTimer) clearInterval(detailTimer);
	});

	async function refreshDetail() {
		if (!selected) return;
		try {
			const [execution, logsResult] = await Promise.all([
				api.get<Partial<WorkspaceExecution>>(`/api/executions/${selected.id}`),
				api.get<LogsResponse>(`/api/executions/${selected.id}/logs?limit=500`)
			]);
			selected = { ...selected, ...execution };
			detailLogs = logsResult.lines;
			if (selected && !['running', 'queued'].includes(selected.status)) stopDetailPolling();
		} catch {
			/* réessaiera au prochain tick */
		}
	}

	function openDetail(execution: WorkspaceExecution) {
		selected = execution;
		detailLogs = [];
		stopDetailPolling();
		refreshDetail();
		detailTimer = setInterval(refreshDetail, 2000);
	}

	function closeDetail() {
		selected = null;
		detailLogs = [];
		stopDetailPolling();
	}

	function stopDetailPolling() {
		if (detailTimer) clearInterval(detailTimer);
		detailTimer = null;
	}

	async function resume() {
		if (!selected) return;
		await api.post(`/api/executions/${selected.id}/resume`, {});
		toast('info', $t('ops.resumed'));
		stopDetailPolling();
		detailTimer = setInterval(refreshDetail, 2000);
		await Promise.all([refreshDetail(), load()]);
	}

	/** Relance une nouvelle exécution du même pipeline (ux-analyse-2). */
	async function rerun(execution: WorkspaceExecution, event?: Event) {
		event?.stopPropagation();
		await api.post(`/api/templates/${execution.template_id}/execute`, {});
		toast('info', $t('exec.rerun_started'));
		await load();
	}

	// Timeline des nœuds reconstituée depuis les logs JSONL
	interface NodeStep {
		id: string;
		status: 'running' | 'success' | 'failed';
		ms?: number;
		rows?: number;
		error?: string;
	}
	const nodeSteps = $derived.by(() => {
		const steps = new Map<string, NodeStep>();
		for (const line of detailLogs) {
			const id = typeof line.node_id === 'string' ? line.node_id : '';
			if (!id) continue;
			if (line.type === 'node_started' && !steps.has(id)) {
				steps.set(id, { id, status: 'running' });
			} else if (line.type === 'node_completed') {
				steps.set(id, {
					id,
					status: 'success',
					ms: typeof line.duration_ms === 'number' ? line.duration_ms : undefined,
					rows: typeof line.rows_out === 'number' ? line.rows_out : undefined
				});
			} else if (line.type === 'node_failed') {
				steps.set(id, {
					id,
					status: 'failed',
					error: typeof line.error === 'string' ? line.error : undefined
				});
			}
		}
		return [...steps.values()];
	});

	const consoleLines = $derived(
		detailLogs.filter((line) => line.type !== 'data_preview' && line.type !== 'checkpoint')
	);

	function statusColor(value: string): string {
		return (
			{
				success: 'text-green-600',
				error: 'text-red-600',
				cancelled: 'text-neutral-400',
				running: 'text-blue-600',
				queued: 'text-amber-600'
			}[value] ?? ''
		);
	}

	function stepIcon(step: NodeStep): string {
		return { running: '▶', success: '✓', failed: '✗' }[step.status];
	}

	function stepColor(step: NodeStep): string {
		return {
			running: 'text-blue-600',
			success: 'text-green-600',
			failed: 'text-red-600'
		}[step.status];
	}

	function logText(line: LogLine): string {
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

	function logColor(line: LogLine): string {
		if (line.type === 'node_failed' || line.type === 'pipeline_failed') return 'text-red-400';
		if (line.type === 'node_completed' || line.type === 'pipeline_completed')
			return 'text-emerald-300';
		return 'text-zinc-300';
	}
</script>

<div class="mx-auto max-w-5xl space-y-4">
	<div class="flex items-center justify-between">
		<div class="flex items-center gap-3">
			<h1 class="text-xl font-semibold">{$t('nav.executions')}</h1>
			<!-- Indicateur temps réel : nombre d'exécutions vivantes -->
			{#if liveCount > 0}
				<span
					class="flex items-center gap-1.5 rounded-full bg-blue-50 px-2.5 py-1 text-xs font-medium text-blue-700"
				>
					<span class="inline-block h-2 w-2 animate-pulse rounded-full bg-blue-500"></span>
					{liveCount}
					{$t('exec.live')}
				</span>
			{:else}
				<span class="flex items-center gap-1.5 text-xs text-neutral-400">
					<span class="inline-block h-2 w-2 rounded-full bg-emerald-400"></span>
					{$t('exec.live_idle')}
				</span>
			{/if}
		</div>
		<div class="flex gap-2 text-sm">
			<select
				bind:value={templateFilter}
				class="max-w-52 rounded-lg border border-neutral-300 bg-white px-2 py-1.5"
			>
				<option value="">{$t('exec.all_pipelines')}</option>
				{#each pipelineNames as name (name)}
					<option value={name}>{name}</option>
				{/each}
			</select>
			<select
				bind:value={status}
				onchange={() => (page = 1)}
				class="rounded-lg border border-neutral-300 bg-white px-2 py-1.5"
			>
				<option value="">{$t('exec.all_statuses')}</option>
				{#each ['success', 'error', 'running', 'queued', 'cancelled'] as s (s)}
					<option value={s}>{statusLabel($t, s)}</option>
				{/each}
			</select>
			<select
				bind:value={triggerType}
				onchange={() => (page = 1)}
				class="rounded-lg border border-neutral-300 bg-white px-2 py-1.5"
			>
				<option value="">{$t('exec.all_triggers')}</option>
				{#each ['manual', 'node', 'test', 'cron', 'webhook', 'file_watcher', 'db_listen'] as tr (tr)}
					<option value={tr}>{triggerLabel($t, tr)}</option>
				{/each}
			</select>
		</div>
	</div>

	{#if error}
		<p class="rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p>
	{/if}

	{#if visibleItems.length === 0}
		<p
			class="rounded-xl border border-dashed border-neutral-300 p-8 text-center text-sm text-neutral-400"
		>
			{$t('exec.empty')}
		</p>
	{:else}
		<div class="overflow-x-auto rounded-xl border border-neutral-200 bg-white">
			<table class="w-full text-sm">
				<thead>
					<tr class="border-b border-neutral-100 text-left text-xs text-neutral-400 uppercase">
						<th class="px-4 py-2">{$t('exec.pipeline')}</th>
						<th class="px-4 py-2">{$t('exec.status')}</th>
						<th class="px-4 py-2">{$t('exec.trigger')}</th>
						<th class="px-4 py-2">{$t('exec.duration')}</th>
						<th class="px-4 py-2">{$t('exec.rows')}</th>
						<th class="px-4 py-2">{$t('exec.date')}</th>
						<th class="px-4 py-2"></th>
					</tr>
				</thead>
				<tbody>
					{#each visibleItems as execution (execution.id)}
						<!-- Clic → page de détail : pipeline en visuel + logs (retour test) -->
						<tr
							class="cursor-pointer border-b border-neutral-50 hover:bg-neutral-50 {selected?.id ===
							execution.id
								? 'bg-neutral-50'
								: ''}"
							onclick={() => goto(`/ops/executions/${execution.id}`)}
						>
							<td class="px-4 py-2">
								<a
									href="/studio/t/{execution.template_id}"
									class="hover:underline"
									onclick={(event) => event.stopPropagation()}
								>
									{execution.template_name}
									<span class="text-neutral-400">v{execution.version_number}</span>
								</a>
							</td>
							<td class="px-4 py-2 font-medium {statusColor(execution.status)}">
								{#if execution.status === 'running' || execution.status === 'queued'}
									<span
										class="mr-1 inline-block h-2 w-2 animate-pulse rounded-full bg-current align-middle"
									></span>
								{/if}
								{statusLabel($t, execution.status)}
								{#if execution.error_message}
									<span
										class="block max-w-64 truncate text-xs font-normal text-red-500"
										title={execution.error_message}
									>
										{execution.error_message}
									</span>
								{/if}
							</td>
							<td class="px-4 py-2 text-neutral-500">{triggerLabel($t, execution.trigger_type)}</td>
							<td class="px-4 py-2 text-neutral-500">
								{execution.duration_ms != null ? `${execution.duration_ms} ms` : '—'}
							</td>
							<td class="px-4 py-2 text-neutral-500">{execution.rows_processed ?? '—'}</td>
							<td class="px-4 py-2 text-neutral-400">
								{new Date(execution.created_at).toLocaleString()}
							</td>
							<td class="px-4 py-2 text-right">
								<button
									class="rounded-lg border border-neutral-200 px-2 py-1 text-xs text-neutral-600 transition hover:bg-neutral-50"
									title={$t('exec.rerun')}
									onclick={(event) => rerun(execution, event)}
								>
									↻
								</button>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>

		<div class="flex items-center justify-between text-sm text-neutral-500">
			<span>{total} {$t('exec.total')}</span>
			<div class="flex gap-2">
				<button
					class="rounded-lg border border-neutral-200 px-3 py-1 disabled:opacity-40"
					disabled={page <= 1}
					onclick={() => (page -= 1)}
				>
					←
				</button>
				<span class="py-1">{page} / {Math.max(1, Math.ceil(total / perPage))}</span>
				<button
					class="rounded-lg border border-neutral-200 px-3 py-1 disabled:opacity-40"
					disabled={page >= Math.ceil(total / perPage)}
					onclick={() => (page += 1)}
				>
					→
				</button>
			</div>
		</div>
	{/if}
</div>

<!-- Drawer de détail : tout voir sans quitter la page -->
{#if selected}
	<button
		class="fixed inset-0 z-30 cursor-default bg-black/10"
		onclick={closeDetail}
		aria-label={$t('common.close')}
	></button>
	<aside
		class="fixed inset-y-0 right-0 z-40 flex w-[30rem] max-w-full flex-col border-l border-neutral-200 bg-white shadow-xl"
	>
		<div class="flex items-center gap-2 border-b border-neutral-100 px-4 py-3">
			<div class="min-w-0 flex-1">
				<p class="truncate text-sm font-semibold">
					{selected.template_name}
					<span class="font-normal text-neutral-400">v{selected.version_number}</span>
				</p>
				<p class="font-mono text-xs text-neutral-400">{selected.id}</p>
			</div>
			<span class="text-sm font-medium {statusColor(selected.status)}">
				{#if selected.status === 'running'}
					<span class="mr-1 inline-block h-2 w-2 animate-pulse rounded-full bg-blue-500"></span>
				{/if}
				{selected.status}
			</span>
			<button
				class="ml-1 px-1 text-neutral-400 hover:text-neutral-600"
				onclick={closeDetail}
				title={$t('common.close')}
			>
				✕
			</button>
		</div>

		<div class="grid grid-cols-3 gap-2 border-b border-neutral-100 px-4 py-2 text-xs">
			<div>
				<p class="text-xs text-neutral-400 uppercase">{$t('exec.trigger')}</p>
				<p>{triggerLabel($t, selected.trigger_type)}</p>
			</div>
			<div>
				<p class="text-xs text-neutral-400 uppercase">{$t('exec.duration')}</p>
				<p>{selected.duration_ms != null ? `${selected.duration_ms} ms` : '—'}</p>
			</div>
			<div>
				<p class="text-xs text-neutral-400 uppercase">{$t('exec.rows')}</p>
				<p>{selected.rows_processed ?? '—'}</p>
			</div>
		</div>

		{#if selected.error_message}
			<p class="border-b border-red-100 bg-red-50 px-4 py-2 text-xs text-red-700">
				{selected.error_message}
			</p>
		{/if}

		<div class="flex gap-2 border-b border-neutral-100 px-4 py-2">
			<a
				href="/studio/t/{selected.template_id}"
				class="rounded-lg border border-neutral-200 px-2.5 py-1 text-xs transition hover:bg-neutral-50"
			>
				{$t('exec.open_studio')}
			</a>
			{#if selected.status === 'error' || selected.status === 'cancelled'}
				<button
					class="rounded-lg border border-neutral-200 px-2.5 py-1 text-xs transition hover:bg-neutral-50"
					onclick={resume}
				>
					↻ {$t('editor.resume_short')}
				</button>
			{/if}
		</div>

		<!-- Timeline des nœuds -->
		<div class="border-b border-neutral-100 px-4 py-2">
			<p class="mb-1 text-xs font-medium text-neutral-400 uppercase">{$t('exec.nodes')}</p>
			{#if nodeSteps.length === 0}
				<p class="py-2 text-xs text-neutral-400">—</p>
			{:else}
				<ul class="space-y-0.5">
					{#each nodeSteps as step (step.id)}
						<li class="flex items-baseline gap-2 text-xs">
							<span class="w-3 {stepColor(step)}">{stepIcon(step)}</span>
							<span class="min-w-0 flex-1 truncate font-mono">{step.id}</span>
							{#if step.status === 'failed' && step.error}
								<span class="max-w-48 truncate text-red-600" title={step.error}>{step.error}</span>
							{:else if step.status === 'success'}
								<span class="shrink-0 text-neutral-400">
									{step.rows ?? '—'} · {step.ms ?? '—'} ms
								</span>
							{/if}
						</li>
					{/each}
				</ul>
			{/if}
		</div>

		<!-- Logs (échelle zinc = terminal sombre constant, thème indépendant) -->
		<div class="min-h-0 flex-1 overflow-auto bg-zinc-900 px-3 py-2">
			{#if consoleLines.length === 0}
				<p class="font-mono text-xs text-zinc-500">{$t('editor.console_empty')}</p>
			{:else}
				{#each consoleLines as line, index (index)}
					<p class="font-mono text-xs leading-relaxed {logColor(line)}">{logText(line)}</p>
				{/each}
			{/if}
		</div>
	</aside>
{/if}

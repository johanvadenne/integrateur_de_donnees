<script lang="ts">
	/**
	 * Détail d'une exécution (retour test) : le pipeline en visuel — badges
	 * d'état, lignes et durées par nœud — au-dessus de la console, pour
	 * comprendre le déroulement. Lecture seule : la version EXÉCUTÉE est
	 * affichée, pas le brouillon courant.
	 */
	import { onDestroy } from 'svelte';
	import { page } from '$app/state';

	import { api } from '$lib/api/client';
	import type { LogLine, LogsResponse, TemplateVersion } from '$lib/api/types';
	import { createPipelineEditor, type PipelineEditor, type TemplateGraph } from '$lib/editor/rete';
	import { t } from '$lib/i18n';
	import { statusLabel, triggerLabel } from '$lib/labels';

	interface ExecutionDetail {
		id: string;
		template_id: string;
		version_number: number | null;
		status: string;
		trigger_type: string;
		mode: string;
		duration_ms: number | null;
		rows_processed: number | null;
		error_message: string | null;
		created_at: string;
	}

	let execution = $state<ExecutionDetail | null>(null);
	let templateName = $state('');
	let lines = $state<LogLine[]>([]);
	let error = $state<string | null>(null);

	let canvasElement = $state<HTMLDivElement | null>(null);
	let editorApi: PipelineEditor | null = null;
	let loadedFor: string | null = null;
	let pollTimer: ReturnType<typeof setInterval> | null = null;

	const executionId = $derived(page.params.id);

	$effect(() => {
		const element = canvasElement;
		const id = executionId;
		if (!element || !id || loadedFor === id) return;
		loadedFor = id;
		load(element, id);
	});
	onDestroy(() => {
		if (pollTimer) clearInterval(pollTimer);
		editorApi?.destroy();
	});

	async function load(element: HTMLDivElement, id: string) {
		error = null;
		try {
			const exec = await api.get<ExecutionDetail>(`/api/executions/${id}`);
			execution = exec;
			const detail = await api.get<{
				template: { name: string };
				latest_version: TemplateVersion | null;
			}>(`/api/templates/${exec.template_id}`);
			templateName = detail.template.name;

			// La version réellement exécutée (repli : dernière publiée)
			let content: TemplateGraph | null = null;
			if (exec.version_number != null) {
				const version = await api.get<TemplateVersion>(
					`/api/templates/${exec.template_id}/versions/${exec.version_number}`
				);
				content = version.content as TemplateGraph;
			} else if (detail.latest_version) {
				content = detail.latest_version.content as TemplateGraph;
			}

			if (!editorApi) {
				editorApi = await createPipelineEditor(element, () => {}, () => {});
			}
			if (content) await editorApi.load(content);

			await refreshLogs(id);
			// Exécution encore en cours → suit en direct
			if (['queued', 'running'].includes(exec.status)) {
				pollTimer = setInterval(async () => {
					const fresh = await api.get<ExecutionDetail>(`/api/executions/${id}`);
					execution = fresh;
					await refreshLogs(id);
					if (!['queued', 'running'].includes(fresh.status) && pollTimer) {
						clearInterval(pollTimer);
						pollTimer = null;
					}
				}, 2000);
			}
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	/** Rejoue les événements des logs sur le canvas (badges par nœud). */
	async function refreshLogs(id: string) {
		const logsResult = await api.get<LogsResponse>(`/api/executions/${id}/logs?limit=500`);
		lines = logsResult.lines;
		editorApi?.clearStatuses();
		for (const line of lines) {
			const nodeId = typeof line.node_id === 'string' ? line.node_id : null;
			if (!nodeId || nodeId.endsWith('::input')) continue;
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
	}

	const visibleLines = $derived(
		lines.filter((line) => line.type !== 'data_preview' && line.type !== 'checkpoint')
	);

	function focusNode(nodeId: string) {
		editorApi?.selectNode(nodeId);
	}

	function lineColor(line: LogLine): string {
		if (line.type === 'node_failed' || line.type === 'pipeline_failed') return 'text-red-400';
		if (line.type === 'node_completed' || line.type === 'pipeline_completed')
			return 'text-emerald-300';
		return 'text-zinc-300';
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

	function statusColor(status: string): string {
		return (
			{
				success: 'bg-green-100 text-green-700',
				error: 'bg-red-100 text-red-700',
				cancelled: 'bg-neutral-100 text-neutral-500',
				running: 'bg-blue-100 text-blue-700',
				queued: 'bg-amber-100 text-amber-700'
			}[status] ?? 'bg-neutral-100 text-neutral-500'
		);
	}
</script>

<div class="flex h-full min-h-0 flex-col gap-3">
	<div class="flex items-center gap-3">
		<a href="/ops/executions" class="text-sm text-neutral-400 hover:text-neutral-600">←</a>
		<div class="min-w-0 flex-1">
			<h1 class="flex items-center gap-2 text-lg font-semibold">
				<span class="truncate">{templateName || '…'}</span>
				{#if execution}
					<span class="rounded-full px-2 py-0.5 text-xs font-medium {statusColor(execution.status)}">
						{statusLabel($t, execution.status)}
					</span>
				{/if}
			</h1>
			{#if execution}
				<p class="text-xs text-neutral-400">
					v{execution.version_number ?? '?'} · {triggerLabel($t, execution.trigger_type)} · {execution.mode}
					· {new Date(execution.created_at).toLocaleString()}
					{#if execution.duration_ms != null}· {execution.duration_ms} ms{/if}
					{#if execution.rows_processed != null}
						· {execution.rows_processed} {$t('canvas.rows')}{/if}
				</p>
			{/if}
		</div>
	</div>

	{#if error}
		<p class="rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p>
	{/if}
	{#if execution?.error_message}
		<p class="rounded-lg bg-red-50 px-3 py-2 text-xs text-red-700">{execution.error_message}</p>
	{/if}

	<!-- Pipeline en visuel : badges d'exécution par nœud -->
	<div class="relative min-h-0 flex-1 overflow-hidden rounded-xl border border-neutral-200">
		<div bind:this={canvasElement} class="editor-canvas absolute inset-0 bg-neutral-50"></div>
	</div>

	<!-- Console (échelle zinc : terminal sombre constant) -->
	<div class="h-56 shrink-0 overflow-auto rounded-xl bg-zinc-900 px-2 py-2 font-mono text-xs leading-relaxed">
		{#if visibleLines.length === 0}
			<p class="px-1 text-zinc-500">{$t('editor.console_empty')}</p>
		{:else}
			{#each visibleLines as line, index (index)}
				{#if typeof line.node_id === 'string' && line.node_id}
					<button
						class="block w-full rounded px-1 text-left {lineColor(line)} hover:bg-zinc-800"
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

<style>
	.editor-canvas :global(> div) {
		width: 100%;
		height: 100%;
	}
</style>

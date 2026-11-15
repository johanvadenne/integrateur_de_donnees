<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { onDestroy, onMount } from 'svelte';

	import { apiFetch } from '#lib/api/client.js';
	import type {
		ExecutionDetail,
		ExecutionLogsResponse,
		FlowGraphNode
	} from '#lib/api/types.js';
	import ExecutionLogTree from '#lib/ops/ExecutionLogTree.svelte';
	import ExecutionStatusBadge from '#lib/ops/ExecutionStatusBadge.svelte';
	import { formatDuration, formatWhen, isTerminal } from '#lib/ops/status.js';
	import { user } from '#lib/stores/auth.js';
	import { environment } from '#lib/stores/context.js';
	import { openFlows } from '#lib/stores/openFlows.js';

	let detail = $state<ExecutionDetail | null>(null);
	let logs = $state<ExecutionLogsResponse | null>(null);
	let error = $state<string | null>(null);
	let busy = $state(false);
	let cancelling = $state(false);
	let pollTimer: ReturnType<typeof setTimeout> | null = null;

	const id = $derived(page.params.id);
	const canCancel = $derived(
		!!detail && (detail.status === 'queued' || detail.status === 'running')
	);
	const hasSchemaDrift = $derived.by(() => {
		const d = detail?.schema_drift;
		if (!d) return false;
		return (d.added?.length ?? 0) > 0 || (d.removed?.length ?? 0) > 0;
	});
	const topoNodes = $derived.by(() => {
		const nodes = detail?.graph?.nodes ?? [];
		return nodes as FlowGraphNode[];
	});

	async function load() {
		if (!id) return;
		busy = true;
		error = null;
		try {
			detail = await apiFetch<ExecutionDetail>(`/api/executions/${id}`);
			logs = await apiFetch<ExecutionLogsResponse>(`/api/executions/${id}/logs`);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
			schedulePoll();
		}
	}

	function schedulePoll() {
		if (pollTimer) clearTimeout(pollTimer);
		if (!detail || isTerminal(detail.status)) return;
		pollTimer = setTimeout(() => void load(), 2000);
	}

	async function cancel() {
		if (!id || !canCancel) return;
		cancelling = true;
		try {
			await apiFetch(`/api/executions/${id}/cancel`, { method: 'POST' });
			await load();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			cancelling = false;
		}
	}

	function exportLogs() {
		if (!logs) return;
		const lines: string[] = [
			`execution ${logs.execution_id}`,
			`status ${logs.status}`,
			logs.error_summary ? `error ${logs.error_summary}` : ''
		];
		for (const n of logs.nodes) {
			lines.push(`# ${n.label} (${n.node_type}) ${n.status}`);
			for (const ev of n.events) {
				lines.push(`  [${ev.at}] ${ev.level} ${ev.message}`);
			}
		}
		const blob = new Blob([lines.filter(Boolean).join('\n') + '\n'], {
			type: 'text/plain;charset=utf-8'
		});
		const url = URL.createObjectURL(blob);
		const a = document.createElement('a');
		a.href = url;
		a.download = `borderflow-execution-${id}.txt`;
		a.click();
		URL.revokeObjectURL(url);
	}

	onMount(() => {
		if (!$user) {
			goto('/login');
			return;
		}
		if (!$environment) {
			goto('/onboarding');
			return;
		}
	});

	$effect(() => {
		const execId = id;
		if (!$user || !$environment || !execId) return;
		detail = null;
		logs = null;
		error = null;
		if (pollTimer) {
			clearTimeout(pollTimer);
			pollTimer = null;
		}
		void load();
	});

	onDestroy(() => {
		if (pollTimer) clearTimeout(pollTimer);
	});
</script>

{#if $user && $environment}
	<div class="page">
		<main>
			<button type="button" class="ghost back" onclick={() => goto('/ops/executions')}
				>← Exécutions</button
			>

			{#if error}
				<p class="banner-error">{error}</p>
			{/if}

			{#if detail && hasSchemaDrift && detail.schema_drift}
				<div class="drift-banner" role="status">
					<strong>Dérive de schéma</strong>
					{#if detail.schema_drift.added.length > 0}
						<p class="drift-line">
							Colonnes ajoutées : <code>{detail.schema_drift.added.join(', ')}</code>
						</p>
					{/if}
					{#if detail.schema_drift.removed.length > 0}
						<p class="drift-line">
							Colonnes retirées : <code>{detail.schema_drift.removed.join(', ')}</code>
						</p>
					{/if}
				</div>
			{/if}

			{#if detail}
				<section class="head">
					<div class="title-row">
						<ExecutionStatusBadge status={detail.status} />
						<h1>{detail.flow_name}</h1>
					</div>
					<div class="meta-row">
						<span>{detail.trigger}</span>
						<span>{formatWhen(detail.started_at ?? detail.created_at)}</span>
						<span>{formatDuration(detail.started_at, detail.finished_at)}</span>
						{#if detail.created_by_name}
							<span>{detail.created_by_name}</span>
						{/if}
					</div>
					{#if detail.error_summary}
						<p class="err">{detail.error_summary}</p>
					{/if}
					<div class="actions">
						{#if canCancel}
							<button
								type="button"
								class="danger"
								disabled={cancelling}
								onclick={() => void cancel()}>Annuler</button
							>
						{/if}
						<a
							class="ghost linkish"
							href={`/flows/${detail.flow_id}`}
							onclick={(e) => {
								e.preventDefault();
								const current = detail;
								if (!current) return;
								openFlows.open({ id: current.flow_id, name: current.flow_name });
								void goto(`/flows/${current.flow_id}`);
							}}>Studio</a
						>
						<button type="button" class="ghost" onclick={exportLogs}>Export</button>
					</div>
				</section>

				<section class="grid">
					<div class="panel">
						<h2>Graphe</h2>
						<ol class="topo">
							{#each topoNodes as n (n.id)}
								<li>
									<span class="ntype">{n.type}</span>
									<span class="nid">{n.id}</span>
								</li>
							{:else}
								<li class="muted">Aucun nœud.</li>
							{/each}
						</ol>
					</div>
					<div class="panel">
						<h2>Logs</h2>
						{#if logs}
							<ExecutionLogTree nodes={logs.nodes} />
						{:else if busy}
							<p class="muted">Chargement…</p>
						{/if}
					</div>
				</section>
			{:else if busy}
				<p class="muted">Chargement…</p>
			{/if}
		</main>
	</div>
{/if}

<style>
	.page {
		height: 100%;
		overflow: auto;
	}
	.ghost {
		border: 1px solid var(--line);
		background: var(--paper);
		border-radius: 8px;
		padding: 0.35rem 0.7rem;
		cursor: pointer;
		color: inherit;
		text-decoration: none;
	}
	.back {
		margin-bottom: 1rem;
	}
	.drift-banner {
		margin-bottom: 1rem;
		padding: 0.75rem 1rem;
		border-radius: 8px;
		border: 1px solid color-mix(in srgb, #e65100 35%, var(--line, #e5e5e5));
		background: color-mix(in srgb, #e65100 10%, transparent);
		font-size: 0.9rem;
	}
	.drift-line {
		margin: 0.35rem 0 0;
	}
	main {
		padding: 1.25rem 1.5rem 2rem;
		max-width: 1100px;
		margin: 0 auto;
	}
	.head {
		margin-bottom: 1.25rem;
	}
	.title-row {
		display: flex;
		align-items: center;
		gap: 0.75rem;
	}
	h1 {
		margin: 0;
		font-family: var(--font-display);
		font-size: 1.45rem;
	}
	h2 {
		margin: 0 0 0.6rem;
		font-size: 1rem;
	}
	.meta-row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.75rem;
		margin-top: 0.45rem;
		color: var(--ink-muted);
		font-size: 0.88rem;
	}
	.err {
		color: var(--danger);
		margin: 0.5rem 0 0;
	}
	.actions {
		display: flex;
		gap: 0.5rem;
		margin-top: 0.75rem;
	}
	.danger {
		border: 1px solid var(--danger);
		background: rgba(155, 44, 44, 0.1);
		color: var(--danger);
		border-radius: 8px;
		padding: 0.35rem 0.7rem;
		cursor: pointer;
	}
	.linkish {
		display: inline-flex;
		align-items: center;
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(12rem, 0.4fr) 1fr;
		gap: 1rem;
	}
	.panel {
		border: 1px solid var(--line);
		background: var(--surface);
		border-radius: 12px;
		padding: 0.85rem 1rem;
		min-height: 12rem;
	}
	.topo {
		margin: 0;
		padding-left: 1.1rem;
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
	}
	.ntype {
		font-weight: 600;
		margin-right: 0.35rem;
	}
	.nid {
		font-size: 0.8rem;
		color: var(--ink-muted);
	}
	.muted {
		color: var(--ink-muted);
	}
	.banner-error {
		background: rgba(155, 44, 44, 0.1);
		border: 1px solid var(--danger);
		color: var(--danger);
		padding: 0.6rem 0.8rem;
		border-radius: 8px;
	}
	@media (max-width: 800px) {
		.grid {
			grid-template-columns: 1fr;
		}
	}
</style>

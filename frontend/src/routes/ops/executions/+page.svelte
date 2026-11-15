<script lang="ts">
	import { goto } from '$app/navigation';
	import { onDestroy, onMount } from 'svelte';

	import { apiFetch } from '#lib/api/client.js';
	import type { ExecutionListItem, ExecutionListResponse } from '#lib/api/types.js';
	import ExecutionStatusBadge from '#lib/ops/ExecutionStatusBadge.svelte';
	import { formatDuration, formatWhen, isTerminal, statusLabel } from '#lib/ops/status.js';
	import { user } from '#lib/stores/auth.js';
	import { environment } from '#lib/stores/context.js';
	import { openFlows } from '#lib/stores/openFlows.js';

	let items = $state<ExecutionListItem[]>([]);
	let error = $state<string | null>(null);
	let busy = $state(false);
	let statusFilter = $state('');
	let flowFilter = $state('');
	let triggerFilter = $state('');
	let flows = $state<{ id: string; name: string }[]>([]);
	let pollTimer: ReturnType<typeof setTimeout> | null = null;

	const hasActive = $derived(items.some((i) => !isTerminal(i.status)));

	async function loadFlowsCatalog() {
		// Catalogue minimal : flux vus via liste exécutions + pas d’endpoint global flows.
		// Les options se remplissent depuis les items.
	}

	async function loadList() {
		if (!$environment) return;
		busy = true;
		error = null;
		try {
			const q = new URLSearchParams();
			q.set('environment_id', $environment.id);
			q.set('limit', '50');
			if (statusFilter) q.set('status', statusFilter);
			if (flowFilter) q.set('flow_id', flowFilter);
			if (triggerFilter) q.set('trigger', triggerFilter);
			const res = await apiFetch<ExecutionListResponse>(`/api/executions?${q}`);
			items = res.items;
			const map = new Map(flows.map((f) => [f.id, f.name]));
			for (const it of res.items) map.set(it.flow_id, it.flow_name);
			flows = [...map.entries()].map(([id, name]) => ({ id, name }));
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
			schedulePoll();
		}
	}

	function schedulePoll() {
		if (pollTimer) clearTimeout(pollTimer);
		const ms = hasActive || items.some((i) => !isTerminal(i.status)) ? 2000 : 10000;
		pollTimer = setTimeout(() => {
			void loadList();
		}, ms);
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
		void loadList();
		void loadFlowsCatalog();
	});

	onDestroy(() => {
		if (pollTimer) clearTimeout(pollTimer);
	});
</script>

{#if $user && $environment}
	<div class="page">
		<main>
			<div class="toolbar">
				<div>
					<h1>Exécutions</h1>
					<nav class="ops-nav" aria-label="Ops">
						<span aria-current="page">Exécutions</span>
						<a href="/ops/schedules">Schedules</a>
						<a href="/ops/webhook-events">Webhooks</a>
						<a href="/ops/schema-registry">Schema Registry</a>
						<a href="/ops/alerts">Alertes</a>
					</nav>
				</div>
				<div class="filters">
					<label>
						Statut
						<select bind:value={statusFilter} onchange={() => void loadList()}>
							<option value="">Tous</option>
							<option value="queued">En file</option>
							<option value="running">En cours</option>
							<option value="succeeded">OK</option>
							<option value="failed">Échec</option>
							<option value="cancelled">Annulé</option>
						</select>
					</label>
					<label>
						Flux
						<select bind:value={flowFilter} onchange={() => void loadList()}>
							<option value="">Tous</option>
							{#each flows as f (f.id)}
								<option value={f.id}>{f.name}</option>
							{/each}
						</select>
					</label>
					<label>
						Déclencheur
						<select bind:value={triggerFilter} onchange={() => void loadList()}>
							<option value="">Tous</option>
							<option value="manual">Manuel</option>
							<option value="api">API</option>
							<option value="schedule">Planif</option>
						</select>
					</label>
					<button type="button" class="ghost" disabled={busy} onclick={() => void loadList()}
						>Actualiser</button
					>
				</div>
			</div>

			{#if error}
				<p class="banner-error">{error}</p>
			{/if}

			{#if items.length === 0 && !busy}
				<div class="empty-block">
					<p class="empty">Aucune exécution.</p>
					<div class="empty-actions">
						<a href="/">Studio</a>
						<button type="button" class="ghost" onclick={() => void loadList()}>Actualiser</button>
					</div>
				</div>
			{:else}
				<ul class="list">
					{#each items as item (item.id)}
						<li>
							<button
								type="button"
								class="row"
								aria-label={`${statusLabel(item.status)}, ${item.flow_name}, ${formatWhen(item.started_at ?? item.created_at)}`}
								onclick={() => goto(`/ops/executions/${item.id}`)}
							>
								<ExecutionStatusBadge status={item.status} />
								<span class="flow">{item.flow_name}</span>
								<span class="meta">{item.trigger}</span>
								<span class="meta">{formatWhen(item.started_at ?? item.created_at)}</span>
								<span class="meta">{formatDuration(item.started_at, item.finished_at)}</span>
								{#if item.error_summary}
									<span class="err" title={item.error_summary}>{item.error_summary}</span>
								{/if}
							</button>
							<a
								class="studio"
								href={`/flows/${item.flow_id}`}
								onclick={(e) => {
									e.preventDefault();
									e.stopPropagation();
									openFlows.open({ id: item.flow_id, name: item.flow_name });
									void goto(`/flows/${item.flow_id}`);
								}}>Studio</a
							>
						</li>
					{/each}
				</ul>
			{/if}
		</main>
	</div>
{/if}

<style>
	.page {
		height: 100%;
		overflow: auto;
		display: flex;
		flex-direction: column;
	}
	.ghost {
		border: 1px solid var(--line);
		background: var(--paper);
		border-radius: 8px;
		padding: 0.35rem 0.7rem;
		cursor: pointer;
		color: inherit;
	}
	main {
		padding: 1.25rem 1.5rem 2rem;
		max-width: 1100px;
		width: 100%;
		margin: 0 auto;
	}
	.toolbar {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		justify-content: space-between;
		gap: 1rem;
		margin-bottom: 1rem;
	}
	h1 {
		margin: 0;
		font-family: var(--font-display);
		font-size: 1.6rem;
	}
	.ops-nav {
		display: flex;
		gap: 0.75rem;
		margin-top: 0.35rem;
		font-size: 0.85rem;
	}
	.ops-nav a {
		color: inherit;
	}
	.filters {
		display: flex;
		flex-wrap: wrap;
		gap: 0.6rem;
		align-items: flex-end;
	}
	.filters label {
		display: flex;
		flex-direction: column;
		gap: 0.2rem;
		font-size: 0.75rem;
		color: var(--ink-muted);
	}
	.filters select {
		border: 1px solid var(--line);
		background: #fff;
		border-radius: 8px;
		padding: 0.4rem 0.55rem;
		min-width: 8rem;
		color: var(--ink);
	}
	.banner-error {
		background: rgba(155, 44, 44, 0.1);
		border: 1px solid var(--danger);
		color: var(--danger);
		padding: 0.6rem 0.8rem;
		border-radius: 8px;
	}
	.empty-block {
		display: grid;
		gap: 0.75rem;
		padding: 1.5rem 0;
	}

	.empty {
		margin: 0;
		color: var(--ink-muted);
	}

	.empty-actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.6rem;
		align-items: center;
	}

	.empty-actions a {
		display: inline-flex;
		align-items: center;
		padding: 0.35rem 0.7rem;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--surface);
		text-decoration: none;
		font-weight: 500;
	}
	.list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 0.45rem;
	}
	.list > li {
		display: grid;
		grid-template-columns: 1fr auto;
		gap: 0.5rem;
		align-items: center;
	}
	.row {
		display: grid;
		grid-template-columns: auto minmax(8rem, 1.4fr) auto auto auto minmax(0, 1.5fr);
		gap: 0.65rem;
		align-items: center;
		width: 100%;
		text-align: left;
		border: 1px solid var(--line);
		background: var(--surface);
		border-radius: 10px;
		padding: 0.55rem 0.75rem;
		cursor: pointer;
		color: inherit;
	}
	.flow {
		font-weight: 600;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.meta {
		font-size: 0.8rem;
		color: var(--ink-muted);
		white-space: nowrap;
	}
	.err {
		font-size: 0.78rem;
		color: var(--danger);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.studio {
		font-size: 0.85rem;
		padding: 0.35rem 0.55rem;
	}
	@media (max-width: 900px) {
		.row {
			grid-template-columns: auto 1fr;
			grid-auto-rows: auto;
		}
	}
</style>

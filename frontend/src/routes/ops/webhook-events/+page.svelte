<script lang="ts">
	import { goto } from '$app/navigation';
	import { onMount } from 'svelte';

	import { apiFetch } from '#lib/api/client.js';
	import { user } from '#lib/stores/auth.js';
	import { environment } from '#lib/stores/context.js';

	type WebhookIngestEvent = {
		id: string;
		hook_id: string;
		flow_name: string;
		ok: boolean;
		reason: string;
		created_at: string;
	};

	let items = $state<WebhookIngestEvent[]>([]);
	let error = $state<string | null>(null);
	let busy = $state(false);
	let okFilter = $state<'fail' | 'all' | 'ok'>('fail');

	function formatWhen(iso: string): string {
		try {
			return new Date(iso).toLocaleString();
		} catch {
			return iso;
		}
	}

	async function loadList() {
		if (!$environment) return;
		busy = true;
		error = null;
		try {
			const q = new URLSearchParams();
			if (okFilter === 'fail') q.set('ok', 'false');
			if (okFilter === 'ok') q.set('ok', 'true');
			q.set('limit', '100');
			const qs = q.toString();
			const res = await apiFetch<{ events: WebhookIngestEvent[] }>(
				`/api/environments/${$environment.id}/webhook-events?${qs}`
			);
			items = res.events ?? [];
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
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
	});
</script>

{#if $user && $environment}
	<div class="page">
		<header class="head">
			<div>
				<h1>Webhooks — ingest</h1>
				<p class="sub">Événements d’appel webhook ({$environment.name})</p>
			</div>
			<nav class="ops-nav" aria-label="Ops">
				<a href="/ops/executions">Exécutions</a>
				<a href="/ops/schedules">Schedules</a>
				<span aria-current="page">Webhooks</span>
				<a href="/ops/schema-registry">Schema Registry</a>
				<a href="/ops/alerts">Alertes</a>
			</nav>
		</header>

		{#if error}
			<p class="err" role="alert">{error}</p>
		{/if}

		<div class="toolbar">
			<label>
				Résultat
				<select bind:value={okFilter} onchange={() => void loadList()} disabled={busy}>
					<option value="fail">Échecs</option>
					<option value="ok">OK</option>
					<option value="all">Tous</option>
				</select>
			</label>
			<button type="button" class="ghost" disabled={busy} onclick={() => void loadList()}
				>Actualiser</button
			>
		</div>

		<table class="grid">
			<thead>
				<tr>
					<th>Quand</th>
					<th>Flux</th>
					<th>Hook</th>
					<th>OK</th>
					<th>Raison</th>
				</tr>
			</thead>
			<tbody>
				{#each items as row (row.id)}
					<tr class:fail={!row.ok}>
						<td>{formatWhen(row.created_at)}</td>
						<td>{row.flow_name}</td>
						<td><code title={row.hook_id}>{row.hook_id.slice(0, 8)}…</code></td>
						<td>{row.ok ? 'oui' : 'non'}</td>
						<td class="reason" title={row.reason}>{row.reason}</td>
					</tr>
				{:else}
					<tr>
						<td colspan="5">{busy ? 'Chargement…' : 'Aucun événement'}</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
{/if}

<style>
	.page {
		max-width: 1100px;
		margin: 0 auto;
		padding: 1.5rem 1rem 3rem;
	}
	.head {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		align-items: flex-start;
		gap: 1rem;
		margin-bottom: 1rem;
	}
	h1 {
		margin: 0;
		font-size: 1.35rem;
	}
	.sub {
		margin: 0.25rem 0 0;
		color: var(--muted, #666);
		font-size: 0.9rem;
	}
	.ops-nav {
		display: flex;
		gap: 0.75rem;
		font-size: 0.9rem;
		align-items: center;
	}
	.ops-nav span {
		font-weight: 600;
	}
	.toolbar {
		display: flex;
		flex-wrap: wrap;
		gap: 1rem;
		align-items: end;
		margin-bottom: 1rem;
	}
	label {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
		font-size: 0.85rem;
	}
	.grid {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.9rem;
	}
	th,
	td {
		text-align: left;
		padding: 0.5rem 0.65rem;
		border-bottom: 1px solid var(--border, #e5e5e5);
		vertical-align: top;
	}
	th {
		font-weight: 600;
	}
	tr.fail td {
		background: color-mix(in srgb, #c62828 8%, transparent);
	}
	.reason {
		max-width: 28rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.err {
		color: #c62828;
		margin: 0 0 1rem;
	}
</style>
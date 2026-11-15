<script lang="ts">
	import { goto } from '$app/navigation';
	import { onMount } from 'svelte';

	import { apiFetch } from '#lib/api/client.js';
	import { user } from '#lib/stores/auth.js';
	import { environment } from '#lib/stores/context.js';

	type LatestSchema = {
		id: number;
		schema: string;
	};

	type VersionsResponse = {
		subject: string;
		versions: number[];
		latest: LatestSchema | null;
	};

	let subjects = $state<string[]>([]);
	let selectedSubject = $state<string | null>(null);
	let versions = $state<number[]>([]);
	let latest = $state<LatestSchema | null>(null);
	let error = $state<string | null>(null);
	let detailError = $state<string | null>(null);
	let busy = $state(false);
	let detailBusy = $state(false);

	async function loadSubjects() {
		if (!$environment) return;
		busy = true;
		error = null;
		try {
			const res = await apiFetch<{ subjects: string[] }>(
				`/api/environments/${$environment.id}/schema-registry/subjects`
			);
			subjects = res.subjects ?? [];
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
			subjects = [];
		} finally {
			busy = false;
		}
	}

	async function loadSubjectDetail(subject: string) {
		if (!$environment) return;
		selectedSubject = subject;
		detailBusy = true;
		detailError = null;
		versions = [];
		latest = null;
		try {
			const res = await apiFetch<VersionsResponse>(
				`/api/environments/${$environment.id}/schema-registry/subjects/${encodeURIComponent(subject)}/versions`
			);
			versions = res.versions ?? [];
			latest = res.latest ?? null;
		} catch (e) {
			detailError = e instanceof Error ? e.message : String(e);
		} finally {
			detailBusy = false;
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
		void loadSubjects();
	});
</script>

{#if $user && $environment}
	<div class="page">
		<header class="head">
			<div>
				<h1>Schema Registry</h1>
				<p class="sub">Sujets Avro / Schémas ({$environment.name})</p>
			</div>
			<nav class="ops-nav" aria-label="Ops">
				<a href="/ops/executions">Exécutions</a>
				<a href="/ops/schedules">Schedules</a>
				<a href="/ops/webhook-events">Webhooks</a>
				<span aria-current="page">Schema Registry</span>
				<a href="/ops/alerts">Alertes</a>
			</nav>
		</header>

		<p class="hint">
			Configurez <code>schema_registry_url</code> sur une connexion Kafka pour lister les sujets.
		</p>

		{#if error}
			<p class="err" role="alert">{error}</p>
		{/if}

		<div class="toolbar">
			<button type="button" class="ghost" disabled={busy} onclick={() => void loadSubjects()}>
				Actualiser
			</button>
		</div>

		<div class="layout">
			<section class="panel" aria-labelledby="subjects-heading">
				<h2 id="subjects-heading" class="panel-title">Sujets</h2>
				<table class="grid">
					<thead>
						<tr>
							<th>Nom</th>
						</tr>
					</thead>
					<tbody>
						{#each subjects as name (name)}
							<tr
								class:selected={selectedSubject === name}
								tabindex="0"
								role="button"
								onclick={() => void loadSubjectDetail(name)}
								onkeydown={(e) => {
									if (e.key === 'Enter' || e.key === ' ') {
										e.preventDefault();
										void loadSubjectDetail(name);
									}
								}}
							>
								<td><code>{name}</code></td>
							</tr>
						{:else}
							<tr>
								<td>{busy ? 'Chargement…' : 'Aucun sujet'}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</section>

			<section class="panel" aria-labelledby="detail-heading">
				<h2 id="detail-heading" class="panel-title">Détail</h2>
				{#if !selectedSubject}
					<p class="muted">Sélectionnez un sujet.</p>
				{:else if detailBusy}
					<p class="muted">Chargement…</p>
				{:else}
					{#if detailError}
						<p class="err" role="alert">{detailError}</p>
					{/if}
					<p class="subject-line">
						<strong>{selectedSubject}</strong>
					</p>
					{#if versions.length > 0}
						<p class="versions">
							Versions :
							{#each versions as v, i (v)}
								<code>{v}</code>{#if i < versions.length - 1},&nbsp;{/if}
							{/each}
						</p>
					{/if}
					{#if latest}
						<p class="meta">
							Dernière version : <code>{latest.id}</code>
						</p>
						<pre class="schema" aria-readonly="true"><code>{latest.schema}</code></pre>
					{:else if !detailError}
						<p class="muted">Aucun schéma pour ce sujet.</p>
					{/if}
				{/if}
			</section>
		</div>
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
	.hint {
		margin: 0 0 1rem;
		font-size: 0.85rem;
		color: var(--muted, #666);
	}
	.toolbar {
		display: flex;
		flex-wrap: wrap;
		gap: 1rem;
		align-items: end;
		margin-bottom: 1rem;
	}
	.layout {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr);
		gap: 1.25rem;
		align-items: start;
	}
	@media (max-width: 768px) {
		.layout {
			grid-template-columns: 1fr;
		}
	}
	.panel-title {
		margin: 0 0 0.65rem;
		font-size: 1rem;
		font-weight: 600;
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
	tr.selected td {
		background: color-mix(in srgb, #1565c0 10%, transparent);
	}
	tbody tr[role='button'] {
		cursor: pointer;
	}
	tbody tr[role='button']:hover td {
		background: color-mix(in srgb, #1565c0 6%, transparent);
	}
	.subject-line {
		margin: 0 0 0.5rem;
		font-size: 0.9rem;
	}
	.versions {
		margin: 0 0 0.75rem;
		font-size: 0.85rem;
	}
	.meta {
		margin: 0 0 0.5rem;
		font-size: 0.85rem;
		color: var(--muted, #666);
	}
	.schema {
		margin: 0;
		padding: 0.75rem;
		font-size: 0.8rem;
		line-height: 1.45;
		overflow: auto;
		max-height: 24rem;
		border: 1px solid var(--border, #e5e5e5);
		border-radius: 4px;
		background: var(--surface-muted, #f8f8f8);
		white-space: pre-wrap;
		word-break: break-word;
	}
	.muted {
		margin: 0;
		color: var(--muted, #666);
		font-size: 0.9rem;
	}
	.err {
		color: #c62828;
		margin: 0 0 1rem;
	}
</style>
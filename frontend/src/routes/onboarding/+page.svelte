<script lang="ts">
	import { goto } from '$app/navigation';
	import { onMount } from 'svelte';

	import { apiFetch } from '#lib/api/client.js';
	import type { Environment } from '#lib/api/types.js';
	import { user } from '#lib/stores/auth.js';
	import { environment, selectEnvironment } from '#lib/stores/context.js';

	let environments = $state<Environment[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);
	let mode = $state<'choose' | 'create'>('choose');
	let envName = $state('');
	let busy = $state(false);

	onMount(async () => {
		if (!$user) {
			goto('/login');
			return;
		}
		await loadEnvironments();
	});

	async function loadEnvironments() {
		loading = true;
		error = null;
		try {
			environments = await apiFetch<Environment[]>('/api/environments');
			mode = environments.length > 0 ? 'choose' : 'create';
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			loading = false;
		}
	}

	function enter(env: Environment) {
		selectEnvironment(env);
		goto('/');
	}

	async function create(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		try {
			const created = await apiFetch<Environment>('/api/environments', {
				method: 'POST',
				body: JSON.stringify({ name: envName })
			});
			enter(created);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}
</script>

<main class="shell">
	<section class="panel">
		<p class="brand">BorderFlow</p>
		<h1>Choisir un environnement</h1>
		<p class="lead">
			Sélectionnez un environnement associé à votre compte, ou créez-en un nouveau. Vous en serez
			administrateur.
		</p>

		{#if loading}
			<p class="muted">Chargement…</p>
		{:else}
			{#if environments.length > 0}
				<div class="tabs" role="tablist">
					<button
						type="button"
						class:active={mode === 'choose'}
						onclick={() => (mode = 'choose')}
					>
						Mes environnements
					</button>
					<button
						type="button"
						class:active={mode === 'create'}
						onclick={() => (mode = 'create')}
					>
						Créer
					</button>
				</div>
			{/if}

			{#if mode === 'choose' && environments.length > 0}
				<ul class="list">
					{#each environments as env}
						<li>
							<button
								type="button"
								class="env"
								class:selected={$environment?.id === env.id}
								onclick={() => enter(env)}
							>
								<span class="name">{env.name}</span>
								<span class="role">{env.role}</span>
							</button>
						</li>
					{/each}
				</ul>
			{:else}
				<form onsubmit={create}>
					<label>
						<span>Nom de l’environnement</span>
						<input
							type="text"
							required
							bind:value={envName}
							placeholder="Production, Équipe data…"
						/>
					</label>
					<button type="submit" disabled={busy}>
						{busy ? 'Création…' : 'Créer et entrer'}
					</button>
				</form>
			{/if}
		{/if}

		{#if error}
			<p class="error" role="alert">{error}</p>
		{/if}
	</section>
</main>

<style>
	.shell {
		min-height: 100vh;
		display: grid;
		place-items: center;
		padding: 1.5rem;
	}

	.panel {
		width: min(100%, 28rem);
		padding: 2rem 1.75rem 1.75rem;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--surface);
		box-shadow: var(--shadow);
	}

	.brand {
		margin: 0 0 1rem;
		font-family: var(--font-display);
		font-weight: 800;
		font-size: 2rem;
		letter-spacing: -0.045em;
	}

	h1 {
		margin: 0;
		font-family: var(--font-display);
		font-size: 1.3rem;
		letter-spacing: -0.03em;
	}

	.lead,
	.muted {
		margin: 0.45rem 0 1.25rem;
		color: var(--ink-muted);
		line-height: 1.45;
	}

	.tabs {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0.35rem;
		padding: 0.3rem;
		margin-bottom: 1.1rem;
		border-radius: 12px;
		background: var(--paper-deep);
	}

	.tabs button {
		border: 0;
		border-radius: 9px;
		padding: 0.55rem 0.75rem;
		background: transparent;
		color: var(--ink-muted);
		font-weight: 500;
		cursor: pointer;
	}

	.tabs button.active {
		background: #fffdf8;
		color: var(--ink);
		box-shadow: 0 1px 3px rgba(20, 32, 28, 0.1);
	}

	.list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.65rem;
	}

	.env {
		width: 100%;
		text-align: left;
		border: 1px solid var(--line);
		border-radius: 12px;
		padding: 0.9rem 1rem;
		background: #fffdf8;
		cursor: pointer;
		display: flex;
		justify-content: space-between;
		gap: 0.75rem;
		align-items: baseline;
	}

	.env:hover,
	.env.selected {
		border-color: var(--accent);
	}

	.name {
		font-weight: 600;
	}

	.role {
		font-size: 0.8rem;
		color: var(--ink-muted);
		text-transform: capitalize;
	}

	form {
		display: grid;
		gap: 1rem;
	}

	label {
		display: grid;
		gap: 0.4rem;
	}

	label span {
		font-size: 0.92rem;
		font-weight: 500;
	}

	input {
		width: 100%;
		border: 1px solid var(--line);
		border-radius: 10px;
		padding: 0.75rem 0.85rem;
		background: #fffdf8;
	}

	input:focus {
		outline: 2px solid color-mix(in srgb, var(--accent) 45%, transparent);
		border-color: var(--accent);
	}

	button[type='submit'] {
		border: 0;
		border-radius: 10px;
		padding: 0.85rem 1rem;
		background: var(--accent);
		color: #f7fff9;
		font-weight: 600;
		cursor: pointer;
	}

	button[type='submit']:disabled {
		opacity: 0.7;
	}

	.error {
		margin: 1rem 0 0;
		color: var(--danger);
		font-size: 0.92rem;
	}
</style>

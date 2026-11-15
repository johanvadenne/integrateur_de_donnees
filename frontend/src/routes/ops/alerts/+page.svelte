<script lang="ts">
	import { goto } from '$app/navigation';
	import { onMount } from 'svelte';

	import { apiFetch } from '#lib/api/client.js';
	import { user } from '#lib/stores/auth.js';
	import { environment } from '#lib/stores/context.js';

	type AlertSettings = {
		enabled: boolean;
		channel: string;
		has_webhook: boolean;
		slack_connection_id: string | null;
		slack_channel: string | null;
		retention_days: number;
	};

	let settings = $state<AlertSettings | null>(null);
	let enabled = $state(false);
	let channel = $state<'webhook' | 'slack'>('webhook');
	let webhookUrl = $state('');
	let slackConnectionId = $state('');
	let slackChannel = $state('');
	let retentionDays = $state(30);
	let error = $state<string | null>(null);
	let message = $state<string | null>(null);
	let busy = $state(false);
	let saving = $state(false);

	function applyFromSettings(s: AlertSettings) {
		settings = s;
		enabled = s.enabled;
		channel = s.channel === 'slack' ? 'slack' : 'webhook';
		webhookUrl = '';
		slackConnectionId = s.slack_connection_id ?? '';
		slackChannel = s.slack_channel ?? '';
		retentionDays = s.retention_days;
	}

	async function load() {
		if (!$environment) return;
		busy = true;
		error = null;
		try {
			const s = await apiFetch<AlertSettings>(
				`/api/environments/${$environment.id}/alerts`
			);
			applyFromSettings(s);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}

	async function save(e: Event) {
		e.preventDefault();
		if (!$environment) return;
		saving = true;
		error = null;
		message = null;
		try {
			const body: Record<string, unknown> = {
				enabled,
				channel,
				retention_days: retentionDays,
				slack_channel: slackChannel.trim() || undefined
			};
			const url = webhookUrl.trim();
			if (url) body.webhook_url = url;
			const sid = slackConnectionId.trim();
			body.slack_connection_id = sid ? sid : null;
			const s = await apiFetch<AlertSettings>(
				`/api/environments/${$environment.id}/alerts`,
				{ method: 'PUT', body: JSON.stringify(body) }
			);
			applyFromSettings(s);
			message = 'Configuration enregistrée.';
		} catch (err) {
			error = err instanceof Error ? err.message : String(err);
		} finally {
			saving = false;
		}
	}

	async function testAlert() {
		if (!$environment) return;
		busy = true;
		error = null;
		message = null;
		try {
			await apiFetch<{ ok: boolean }>(
				`/api/environments/${$environment.id}/alerts/test`,
				{ method: 'POST' }
			);
			message = 'Alerte test envoyée.';
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}

	async function purge() {
		if (!$environment) return;
		busy = true;
		error = null;
		message = null;
		try {
			const res = await apiFetch<{ deleted: number }>(
				`/api/environments/${$environment.id}/alerts/purge`,
				{ method: 'POST' }
			);
			message = `Purge : ${res.deleted} exécution(s) supprimée(s).`;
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
		void load();
	});
</script>

{#if $user && $environment}
	<div class="page">
		<header class="head">
			<div>
				<h1>Alertes</h1>
				<p class="sub">Échecs d’exécution ({$environment.name})</p>
			</div>
			<nav class="ops-nav" aria-label="Ops">
				<a href="/ops/executions">Exécutions</a>
				<a href="/ops/schedules">Schedules</a>
				<a href="/ops/webhook-events">Webhooks</a>
				<a href="/ops/schema-registry">Schema Registry</a>
				<span aria-current="page">Alertes</span>
			</nav>
		</header>

		<p class="hint">
			Notification sur échec d’exécution : webhook HTTP ou connexion Slack du studio.
		</p>

		{#if error}
			<p class="err" role="alert">{error}</p>
		{/if}
		{#if message}
			<p class="ok" role="status">{message}</p>
		{/if}

		<form class="form" onsubmit={save}>
			<label class="check">
				<input type="checkbox" bind:checked={enabled} disabled={busy || saving} />
				Alertes activées
			</label>

			<label>
				Canal
				<select bind:value={channel} disabled={busy || saving}>
					<option value="webhook">Webhook</option>
					<option value="slack">Slack</option>
				</select>
			</label>

			{#if channel === 'webhook'}
				<label>
					URL webhook
					<input
						type="url"
						bind:value={webhookUrl}
						disabled={busy || saving}
						placeholder={settings?.has_webhook
							? 'URL enregistrée — saisir pour remplacer'
							: 'https://…'}
						autocomplete="off"
					/>
				</label>
				{#if settings?.has_webhook && !webhookUrl.trim()}
					<p class="muted">Une URL webhook est déjà configurée (non affichée).</p>
				{/if}
			{:else}
				<label>
					Connexion Slack (UUID)
					<input
						type="text"
						bind:value={slackConnectionId}
						disabled={busy || saving}
						placeholder="uuid connexion type slack"
						autocomplete="off"
					/>
				</label>
				<label>
					Canal Slack
					<input
						type="text"
						bind:value={slackChannel}
						disabled={busy || saving}
						placeholder="#ops ou ID canal"
					/>
				</label>
			{/if}

			<label>
				Rétention (jours)
				<input
					type="number"
					min="1"
					max="3650"
					bind:value={retentionDays}
					disabled={busy || saving}
				/>
			</label>

			<div class="actions">
				<button type="submit" class="primary" disabled={saving || busy}>Enregistrer</button>
				<button type="button" class="ghost" disabled={busy || saving} onclick={() => void testAlert()}>
					Test
				</button>
				<button type="button" class="ghost" disabled={busy || saving} onclick={() => void purge()}>
					Purge rétention
				</button>
			</div>
		</form>
	</div>
{/if}

<style>
	.page {
		max-width: 640px;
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
		flex-wrap: wrap;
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
	.form {
		display: flex;
		flex-direction: column;
		gap: 1rem;
	}
	label {
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
		font-size: 0.9rem;
	}
	.check {
		flex-direction: row;
		align-items: center;
		gap: 0.5rem;
	}
	input[type='text'],
	input[type='url'],
	input[type='number'],
	select {
		padding: 0.45rem 0.55rem;
		border: 1px solid var(--border, #e5e5e5);
		border-radius: 4px;
		font: inherit;
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		margin-top: 0.25rem;
	}
	.primary {
		padding: 0.45rem 0.9rem;
		border-radius: 6px;
		border: 1px solid transparent;
		background: #1565c0;
		color: #fff;
		cursor: pointer;
		font: inherit;
	}
	.ghost {
		padding: 0.45rem 0.9rem;
		border-radius: 6px;
		border: 1px solid var(--border, #e5e5e5);
		background: var(--paper, #fff);
		cursor: pointer;
		font: inherit;
	}
	.ghost:disabled,
	.primary:disabled {
		opacity: 0.6;
		cursor: not-allowed;
	}
	.err {
		color: #c62828;
		margin: 0 0 1rem;
	}
	.ok {
		color: #2e7d32;
		margin: 0 0 1rem;
	}
	.muted {
		margin: -0.5rem 0 0;
		font-size: 0.85rem;
		color: var(--muted, #666);
	}
</style>
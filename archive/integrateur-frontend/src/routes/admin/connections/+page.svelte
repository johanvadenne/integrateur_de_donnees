<script lang="ts">
	import { onMount } from 'svelte';

	import { api, ApiError } from '$lib/api/client';
	import type { ConnectionInfo } from '$lib/api/types';
	import ConnectionFormModal from '$lib/components/ConnectionFormModal.svelte';
	import { t } from '$lib/i18n';
	import { capabilityLabel } from '$lib/labels';
	import { currentWorkspace } from '$lib/stores/context';
	import { toast } from '$lib/stores/toast';

	let connections = $state<ConnectionInfo[]>([]);
	let error = $state<string | null>(null);
	let testResult = $state<Record<string, { ok: boolean; message: string } | 'pending'>>({});

	// Formulaire (création / édition) dans une modale (retour test 03)
	let formOpen = $state(false);
	let editing = $state<ConnectionInfo | null>(null);

	// OAuth2 (lot 3E)
	interface OAuthProvider {
		provider: string;
		client_id: string;
		has_secret: boolean;
		scopes: string | null;
		enabled: boolean;
	}
	let oauthProviders = $state<OAuthProvider[]>([]);
	let oauthAvailable = $state<string[]>([]);
	let isInstanceAdmin = $state(false);
	let oauthName = $state('');
	let oauthOpen = $state(false);
	let clientId = $state<Record<string, string>>({});
	let clientSecret = $state<Record<string, string>>({});

	const providerLabels: Record<string, string> = {
		google: 'Google',
		microsoft: 'Microsoft',
		reddit: 'Reddit',
		linkedin: 'LinkedIn',
		meta: 'Messenger (Meta)'
	};
	const providerLabel = (p: string) => providerLabels[p] ?? p;
	const hasSecret = (p: string) =>
		oauthProviders.find((x) => x.provider === p)?.has_secret ?? false;

	const wsId = $derived($currentWorkspace?.id);

	onMount(async () => {
		const params = new URLSearchParams(location.search);
		const outcome = params.get('oauth');
		if (outcome === 'connected') {
			toast('success', $t('oauth.connected'));
			if (wsId) load(wsId).catch(() => {});
		} else if (outcome === 'error') {
			error = params.get('message') || 'OAuth';
		}
		if (outcome) history.replaceState(null, '', location.pathname);

		try {
			const res = await api.get<{ providers: OAuthProvider[]; available: string[] }>(
				'/api/settings/oauth-providers'
			);
			oauthProviders = res.providers;
			oauthAvailable = res.available;
			isInstanceAdmin = true;
			for (const provider of res.providers) clientId[provider.provider] = provider.client_id;
		} catch {
			isInstanceAdmin = false;
			oauthAvailable = ['google', 'microsoft', 'reddit', 'linkedin', 'meta'];
		}
	});

	$effect(() => {
		if (wsId) load(wsId).catch((e) => (error = String(e.message ?? e)));
	});

	async function load(ws: string) {
		connections = await api.get<ConnectionInfo[]>(`/api/workspaces/${ws}/connections`);
	}

	function openCreate() {
		editing = null;
		formOpen = true;
	}
	function openEdit(connection: ConnectionInfo) {
		editing = connection;
		formOpen = true;
	}

	async function remove(connection: ConnectionInfo) {
		if (!wsId || !confirm($t('conn.confirm_delete'))) return;
		await api.delete(`/api/workspaces/${wsId}/connections/${connection.id}`);
		await load(wsId);
	}

	async function test(connection: ConnectionInfo) {
		if (!wsId) return;
		testResult[connection.id] = 'pending';
		try {
			const res = await api.post<{ ok: boolean; message: string; duration_ms: number }>(
				`/api/workspaces/${wsId}/connections/${connection.id}/test`
			);
			testResult[connection.id] = { ok: res.ok, message: `${res.message} (${res.duration_ms} ms)` };
		} catch (e) {
			testResult[connection.id] = {
				ok: false,
				message: e instanceof ApiError ? e.message : String(e)
			};
		}
	}

	async function saveProvider(provider: string) {
		try {
			await api.put('/api/settings/oauth-providers', {
				provider,
				client_id: (clientId[provider] ?? '').trim(),
				client_secret: (clientSecret[provider] ?? '').trim() || undefined
			});
			clientSecret[provider] = '';
			toast('success', $t('oauth.saved'));
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	async function connect(provider: string) {
		if (!wsId) return;
		try {
			const res = await api.post<{ authorization_url: string }>(
				`/api/workspaces/${wsId}/oauth/${provider}/start`,
				{ name: oauthName.trim() || providerLabel(provider) }
			);
			window.location.href = res.authorization_url;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}
</script>

<div class="mx-auto max-w-5xl space-y-4">
	<div class="flex items-start justify-between">
		<div>
			<h1 class="text-xl font-semibold">{$t('nav.connections')}</h1>
			<p class="text-sm text-neutral-500">{$t('conn.subtitle')}</p>
		</div>
		<button
			class="rounded-lg bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white transition hover:bg-indigo-500"
			onclick={openCreate}
		>
			＋ {$t('conn.create_title')}
		</button>
	</div>

	{#if error}
		<p class="rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p>
	{/if}

	<!-- Liste des connexions -->
	{#if connections.length === 0}
		<p
			class="rounded-xl border border-dashed border-neutral-300 p-8 text-center text-sm text-neutral-400"
		>
			{$t('conn.empty')}
		</p>
	{:else}
		<ul class="space-y-2">
			{#each connections as connection (connection.id)}
				<li
					class="flex items-center justify-between rounded-xl border border-neutral-200 bg-white px-4 py-3"
				>
					<div class="min-w-0">
						<p class="text-sm font-medium">{connection.name}</p>
						<p class="truncate font-mono text-xs text-neutral-400">
							{connection.connector_type} · {capabilityLabel($t, connection.capabilities)}
							{#if connection.has_credentials}· 🔒 {$t('conn.has_secrets')}{/if}
							· {connection.used_by_pipelines ?? 0}
							{$t('conn.pipelines')}
							{#if connection.last_tested_at}
								· {$t('conn.last_test')}
								{new Date(connection.last_tested_at).toLocaleString()}
								{connection.last_test_ok ? '✓' : '✗'}
							{/if}
						</p>
						{#if testResult[connection.id] === 'pending'}
							<p class="mt-1 animate-pulse text-xs text-neutral-400">{$t('conn.testing')}</p>
						{:else if testResult[connection.id]}
							{@const result = testResult[connection.id] as { ok: boolean; message: string }}
							<p class="mt-1 text-xs {result.ok ? 'text-green-700' : 'text-red-600'}">
								{result.ok ? '✓' : '✗'}
								{result.message}
							</p>
						{/if}
					</div>
					<div class="flex shrink-0 items-center gap-2">
						<button
							class="rounded-lg border border-neutral-200 px-3 py-1.5 text-xs transition hover:bg-neutral-50"
							onclick={() => test(connection)}
						>
							{$t('conn.test')}
						</button>
						<button
							class="rounded-lg border border-neutral-200 px-3 py-1.5 text-xs transition hover:bg-neutral-50"
							onclick={() => openEdit(connection)}
						>
							{$t('common.edit')}
						</button>
						<button
							class="rounded-lg border border-red-200 px-3 py-1.5 text-xs text-red-600 transition hover:bg-red-50"
							onclick={() => remove(connection)}
						>
							{$t('common.delete')}
						</button>
					</div>
				</li>
			{/each}
		</ul>
	{/if}

	<!-- OAuth (lot 3E) : connexion Google/Microsoft… + config fournisseur (admin) -->
	<section class="space-y-3 rounded-xl border border-neutral-200 bg-white p-4 text-sm">
		<button
			class="flex w-full items-center gap-2 text-left font-medium"
			onclick={() => (oauthOpen = !oauthOpen)}
		>
			<span class="text-neutral-400">{oauthOpen ? '▾' : '▸'}</span>
			{$t('oauth.section')}
		</button>
		{#if oauthOpen}
			<div class="flex flex-wrap items-end gap-2">
				<label class="block">
					<span class="mb-1 block text-xs text-neutral-600">{$t('oauth.name')}</span>
					<input
						type="text"
						bind:value={oauthName}
						placeholder="Google / Microsoft…"
						class="rounded-lg border border-neutral-300 px-2 py-1.5"
					/>
				</label>
				{#each oauthAvailable as provider (provider)}
					<button
						class="rounded-lg border border-neutral-300 px-3 py-1.5 font-medium transition hover:bg-neutral-50"
						onclick={() => connect(provider)}
					>
						🔗 {$t('oauth.connect')}
						{providerLabel(provider)}
					</button>
				{/each}
			</div>

			{#if isInstanceAdmin}
				<details class="rounded-lg border border-neutral-100 p-2">
					<summary class="cursor-pointer text-xs text-neutral-500"
						>{$t('oauth.provider_config')}</summary
					>
					{#each oauthAvailable as provider (provider)}
						<div class="mt-2 grid grid-cols-1 items-end gap-2 sm:grid-cols-4">
							<label class="block sm:col-span-2">
								<span class="mb-1 block text-xs text-neutral-600"
									>{providerLabel(provider)} client_id</span
								>
								<input
									type="text"
									bind:value={clientId[provider]}
									class="w-full rounded-lg border border-neutral-300 px-2 py-1.5"
								/>
							</label>
							<label class="block">
								<span class="mb-1 block text-xs text-neutral-600">
									client_secret {hasSecret(provider) ? '(défini)' : ''}
								</span>
								<input
									type="password"
									bind:value={clientSecret[provider]}
									placeholder="••••••"
									class="w-full rounded-lg border border-neutral-300 px-2 py-1.5"
								/>
							</label>
							<button
								class="rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white transition hover:bg-indigo-500"
								onclick={() => saveProvider(provider)}
							>
								{$t('oauth.save')}
							</button>
						</div>
					{/each}
					<p class="mt-1 text-xs text-neutral-400">{$t('oauth.redirect_hint')}</p>
				</details>
			{/if}
		{/if}
	</section>
</div>

{#if wsId}
	<ConnectionFormModal
		bind:open={formOpen}
		{wsId}
		connection={editing}
		onSaved={() => wsId && load(wsId)}
	/>
{/if}

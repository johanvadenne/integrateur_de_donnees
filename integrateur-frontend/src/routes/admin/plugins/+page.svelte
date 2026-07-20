<script lang="ts">
	import { api } from '$lib/api/client';
	import type { Plugin } from '$lib/api/types';
	import { t } from '$lib/i18n';
	import { currentWorkspace } from '$lib/stores/context';

	let plugins = $state<Plugin[]>([]);
	let error = $state<string | null>(null);
	let busy = $state(false);

	let name = $state('');
	let version = $state('1.0.0');
	let description = $state('');
	let file = $state<File | null>(null);

	const wsId = $derived($currentWorkspace?.id);

	$effect(() => {
		if (wsId) load(wsId).catch((e) => (error = String(e.message ?? e)));
	});

	async function load(ws: string) {
		plugins = await api.get<Plugin[]>(`/api/workspaces/${ws}/plugins`);
	}

	/** Fichier binaire → base64 (par blocs pour éviter la limite d'arguments). */
	async function toBase64(f: File): Promise<string> {
		const bytes = new Uint8Array(await f.arrayBuffer());
		let binary = '';
		const chunk = 0x8000;
		for (let i = 0; i < bytes.length; i += chunk) {
			binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
		}
		return btoa(binary);
	}

	async function install(event: SubmitEvent) {
		event.preventDefault();
		if (!wsId || !file) return;
		error = null;
		busy = true;
		try {
			await api.post(`/api/workspaces/${wsId}/plugins`, {
				manifest: {
					name: name.trim(),
					version: version.trim(),
					type: 'transformer',
					interface: 'transformer/v1',
					description: description.trim() || undefined
				},
				wasm_base64: await toBase64(file)
			});
			name = '';
			description = '';
			file = null;
			await load(wsId);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}

	async function uninstall(plugin: Plugin) {
		if (!wsId || !confirm($t('plug.confirm_delete'))) return;
		await api.delete(`/api/workspaces/${wsId}/plugins/${plugin.id}`);
		await load(wsId);
	}
</script>

<div class="mx-auto max-w-5xl space-y-4">
	<div>
		<h1 class="text-xl font-semibold">{$t('nav.plugins')}</h1>
		<p class="text-sm text-neutral-500">{$t('plug.subtitle')}</p>
	</div>

	<!-- Installation (T-112) -->
	<form
		onsubmit={install}
		class="grid grid-cols-1 gap-3 rounded-xl border border-neutral-200 bg-white p-4 text-sm sm:grid-cols-2 lg:grid-cols-5"
	>
		<label class="block lg:col-span-2">
			<span class="mb-1 block text-xs text-neutral-600">{$t('plug.file')}</span>
			<input
				type="file"
				accept=".wasm"
				required
				onchange={(e) => (file = e.currentTarget.files?.[0] ?? null)}
				class="w-full rounded-lg border border-neutral-300 px-2 py-1.5 text-xs file:mr-2 file:rounded file:border-0 file:bg-neutral-100 file:px-2 file:py-1"
			/>
		</label>
		<label class="block">
			<span class="mb-1 block text-xs text-neutral-600">{$t('plug.name')}</span>
			<input
				type="text"
				bind:value={name}
				required
				pattern="[a-z0-9][a-z0-9\-_]*"
				class="w-full rounded-lg border border-neutral-300 px-2 py-1.5"
			/>
		</label>
		<label class="block">
			<span class="mb-1 block text-xs text-neutral-600">{$t('plug.version')}</span>
			<input
				type="text"
				bind:value={version}
				required
				class="w-full rounded-lg border border-neutral-300 px-2 py-1.5"
			/>
		</label>
		<div class="flex items-end">
			<button
				type="submit"
				disabled={busy}
				class="w-full rounded-lg bg-indigo-600 py-1.5 font-medium text-white transition hover:bg-indigo-500 disabled:opacity-50"
			>
				{busy ? '…' : $t('plug.install')}
			</button>
		</div>
		<label class="block sm:col-span-2 lg:col-span-5">
			<span class="mb-1 block text-xs text-neutral-600">{$t('plug.description')}</span>
			<input
				type="text"
				bind:value={description}
				class="w-full rounded-lg border border-neutral-300 px-2 py-1.5"
			/>
		</label>
	</form>

	{#if error}
		<p class="rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p>
	{/if}

	{#if plugins.length === 0}
		<p
			class="rounded-xl border border-dashed border-neutral-300 p-8 text-center text-sm text-neutral-400"
		>
			{$t('plug.empty')}
		</p>
	{:else}
		<ul class="space-y-2">
			{#each plugins as plugin (plugin.id)}
				<li
					class="flex items-center justify-between rounded-xl border border-neutral-200 bg-white px-4 py-3"
				>
					<div class="min-w-0">
						<p class="text-sm font-medium">
							{plugin.name}
							<span class="ml-1 font-normal text-neutral-400">v{plugin.version}</span>
						</p>
						<p class="truncate text-xs text-neutral-400">
							{plugin.manifest?.description ?? plugin.plugin_type} ·
							{$t('plug.node_hint')}
							<code class="rounded bg-neutral-100 px-1">plugin/{plugin.name}</code>
						</p>
					</div>
					<button
						class="shrink-0 rounded-lg border border-red-200 px-3 py-1.5 text-xs text-red-600 transition hover:bg-red-50"
						onclick={() => uninstall(plugin)}
					>
						{$t('common.delete')}
					</button>
				</li>
			{/each}
		</ul>
	{/if}
</div>

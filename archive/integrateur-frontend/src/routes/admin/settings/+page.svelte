<script lang="ts">
	import { api } from '$lib/api/client';
	import type { EffectiveSettings } from '$lib/api/types';
	import { t } from '$lib/i18n';
	import { currentWorkspace } from '$lib/stores/context';

	let scope = $state<'workspace' | 'instance'>('workspace');
	let settings = $state<EffectiveSettings>({});
	let drafts = $state<Record<string, string>>({});
	let error = $state<string | null>(null);
	let notice = $state<string | null>(null);

	const wsId = $derived($currentWorkspace?.id);

	$effect(() => {
		// dépendances explicites : recharge au changement d'onglet ou de workspace
		const currentScope = scope;
		const ws = wsId;
		load(currentScope, ws).catch((e) => (error = String(e.message ?? e)));
	});

	async function load(currentScope: 'workspace' | 'instance', ws: string | undefined) {
		error = null;
		const url =
			currentScope === 'instance'
				? '/api/settings/instance'
				: ws
					? `/api/workspaces/${ws}/settings`
					: null;
		if (!url) return;
		settings = await api.get<EffectiveSettings>(url);
		drafts = Object.fromEntries(
			Object.entries(settings).map(([key, s]) => [key, JSON.stringify(s.value)])
		);
	}

	/** Contrôle adapté à chaque paramètre (audit UX : tout était du JSON à la main). */
	const CHOICES: Record<string, string[]> = {
		default_log_verbosity: ['debug', 'info', 'warn', 'error'],
		default_on_error: ['stop', 'continue']
	};
	const BOOLEANS = ['checkpoint_enabled'];
	const NUMBERS = [
		'max_memory_mb',
		'max_execution_time_s',
		'default_retry_count',
		'default_retry_delay_ms',
		'default_batch_size',
		'default_parallel_branches',
		'data_preview_max_rows'
	];

	/** Valeur brouillon → valeur nue (sans guillemets JSON) pour les contrôles. */
	function plain(key: string): string {
		const raw = drafts[key] ?? '';
		try {
			const parsed = JSON.parse(raw);
			return typeof parsed === 'string' ? parsed : String(parsed);
		} catch {
			return raw;
		}
	}
	function setPlain(key: string, value: string | boolean | number) {
		drafts[key] = JSON.stringify(value);
	}

	function putUrl(): string {
		return scope === 'instance' ? '/api/settings/instance' : `/api/workspaces/${wsId}/settings`;
	}

	/** Surcharge un paramètre au niveau courant. */
	async function override(key: string) {
		error = null;
		let value: unknown;
		try {
			value = JSON.parse(drafts[key]);
		} catch {
			value = drafts[key]; // chaîne brute (ex: info, stop)
		}
		try {
			await api.put(putUrl(), { [key]: value });
			notice = $t('set.saved');
			setTimeout(() => (notice = null), 2000);
			await load(scope, wsId);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	/** Supprime la surcharge (retour à la valeur héritée). */
	async function reset(key: string) {
		error = null;
		try {
			await api.put(putUrl(), { [key]: null });
			await load(scope, wsId);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	function isOverridden(key: string): boolean {
		return settings[key]?.source === scope;
	}

	/** Libellés/descriptions des clés connues (retour test : page explicite). */
	const KNOWN_KEYS = [
		'max_memory_mb',
		'max_execution_time_s',
		'default_log_verbosity',
		'default_on_error',
		'default_retry_count',
		'default_retry_delay_ms',
		'default_batch_size',
		'default_parallel_branches',
		'checkpoint_enabled',
		'data_preview_max_rows'
	];
	function keyLabel(key: string): string {
		return KNOWN_KEYS.includes(key) ? $t(`setk.${key}`) : key;
	}
	function keyDescription(key: string): string {
		return KNOWN_KEYS.includes(key) ? $t(`setk.${key}_desc`) : '';
	}
</script>

<div class="mx-auto max-w-5xl space-y-4">
	<div>
		<h1 class="text-xl font-semibold">{$t('nav.settings')}</h1>
		<p class="text-sm text-neutral-500">{$t('set.subtitle')}</p>
	</div>

	<div class="flex rounded-lg bg-neutral-100 p-0.5 text-xs" style="width: fit-content">
		<button
			class="rounded-md px-3 py-1 {scope === 'workspace'
				? 'bg-white font-medium shadow-sm'
				: 'text-neutral-500'}"
			onclick={() => (scope = 'workspace')}
		>
			{$t('set.scope_workspace')}
		</button>
		<button
			class="rounded-md px-3 py-1 {scope === 'instance'
				? 'bg-white font-medium shadow-sm'
				: 'text-neutral-500'}"
			onclick={() => (scope = 'instance')}
		>
			{$t('set.scope_instance')}
		</button>
	</div>

	{#if error}
		<p class="rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p>
	{/if}
	{#if notice}
		<p class="rounded-lg bg-green-50 px-3 py-2 text-sm text-green-700">{notice}</p>
	{/if}

	<div class="overflow-hidden rounded-xl border border-neutral-200 bg-white">
		<table class="w-full text-sm">
			<thead class="border-b border-neutral-100 bg-neutral-50 text-left text-xs text-neutral-500">
				<tr>
					<th class="px-4 py-2 font-medium">{$t('set.key')}</th>
					<th class="px-4 py-2 font-medium">{$t('set.value')}</th>
					<th class="px-4 py-2 font-medium">{$t('set.origin')}</th>
					<th class="px-4 py-2"></th>
				</tr>
			</thead>
			<tbody>
				{#each Object.entries(settings) as [key, setting] (key)}
					<tr class="border-b border-neutral-50">
						<td class="max-w-sm px-4 py-2">
							<p class="text-sm font-medium">{keyLabel(key)}</p>
							{#if keyDescription(key)}
								<p class="text-xs text-neutral-400">{keyDescription(key)}</p>
							{/if}
							<p class="font-mono text-xs text-neutral-300">{key}</p>
						</td>
						<td class="px-4 py-2">
							{#if BOOLEANS.includes(key)}
								<label class="flex items-center gap-2 text-xs text-neutral-600">
									<input
										type="checkbox"
										checked={plain(key) === 'true'}
										onchange={(e) => setPlain(key, e.currentTarget.checked)}
									/>
									{plain(key) === 'true' ? $t('set.enabled') : $t('set.disabled')}
								</label>
							{:else if CHOICES[key]}
								<select
									value={plain(key)}
									onchange={(e) => setPlain(key, e.currentTarget.value)}
									class="w-36 rounded-lg border border-neutral-200 bg-white px-2 py-1 text-xs"
								>
									{#each CHOICES[key] as choice (choice)}
										<option value={choice}>{choice}</option>
									{/each}
								</select>
							{:else if NUMBERS.includes(key)}
								<input
									type="number"
									value={plain(key)}
									onchange={(e) => setPlain(key, Number(e.currentTarget.value))}
									class="w-36 rounded-lg border border-neutral-200 px-2 py-1 text-xs focus:border-neutral-400 focus:outline-none"
								/>
							{:else}
								<input
									type="text"
									bind:value={drafts[key]}
									class="w-36 rounded-lg border border-neutral-200 px-2 py-1 font-mono text-xs focus:border-neutral-400 focus:outline-none"
								/>
							{/if}
						</td>
						<td class="px-4 py-2">
							{#if scope === 'instance' || isOverridden(key)}
								<span class="rounded-full bg-amber-50 px-2 py-0.5 text-xs text-amber-700">
									{scope === 'instance' ? setting.source : $t('set.overridden')}
								</span>
							{:else}
								<span class="rounded-full bg-neutral-100 px-2 py-0.5 text-xs text-neutral-500">
									{$t('set.inherited')} ({setting.source})
								</span>
							{/if}
						</td>
						<td class="px-4 py-2 text-right">
							<button
								class="rounded-lg border border-neutral-200 px-2 py-1 text-xs transition hover:bg-neutral-50"
								onclick={() => override(key)}
							>
								{$t('set.override')}
							</button>
							{#if scope === 'workspace' && isOverridden(key)}
								<button
									class="ml-1 rounded-lg border border-neutral-200 px-2 py-1 text-xs text-neutral-500 transition hover:bg-neutral-50"
									onclick={() => reset(key)}
								>
									{$t('set.reset')}
								</button>
							{/if}
						</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
</div>

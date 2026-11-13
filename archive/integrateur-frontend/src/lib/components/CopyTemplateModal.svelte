<script lang="ts">
	/** Copie d'un template vers un projet (éventuellement d'un autre workspace). */
	import { api } from '$lib/api/client';
	import type { Page, Project, Template } from '$lib/api/types';
	import { t } from '$lib/i18n';
	import { workspaces } from '$lib/stores/context';
	import { toast } from '$lib/stores/toast';

	import Modal from './Modal.svelte';

	let {
		open = $bindable(false),
		template
	}: {
		open?: boolean;
		template: Template | null;
	} = $props();

	let targetWs = $state('');
	let targetProject = $state('');
	let projects = $state<Project[]>([]);
	let busy = $state(false);
	let result = $state<{ overwritten: boolean; missing_connections: string[] } | null>(null);

	$effect(() => {
		if (open) {
			result = null;
			targetWs = $workspaces[0]?.id ?? '';
		}
	});

	// Charge les projets du workspace cible sélectionné
	$effect(() => {
		const ws = targetWs;
		if (!ws) {
			projects = [];
			return;
		}
		api
			.get<Page<Project>>(`/api/workspaces/${ws}/projects?per_page=100`)
			.then((r) => {
				projects = r.items;
				targetProject = projects[0]?.id ?? '';
			})
			.catch(() => (projects = []));
	});

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!template || !targetProject || busy) return;
		busy = true;
		try {
			result = await api.post(`/api/templates/${template.id}/copy`, {
				target_project_id: targetProject
			});
			toast('success', $t('migrate.copied'));
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		} finally {
			busy = false;
		}
	}
</script>

<Modal bind:open title={$t('migrate.copy_template')}>
	{#if result}
		<div class="space-y-2 text-sm">
			<p class="text-green-700">
				✓ {template?.name}{result.overwritten ? ` · ${$t('migrate.overwritten')}` : ''}
			</p>
			{#if result.missing_connections.length > 0}
				<div class="rounded-lg bg-amber-50 px-3 py-2 text-amber-800">
					<p class="font-medium">{$t('migrate.missing_connections')}</p>
					<ul class="mt-1 list-inside list-disc font-mono text-xs">
						{#each result.missing_connections as id (id)}
							<li>{id}</li>
						{/each}
					</ul>
				</div>
			{/if}
			<div class="flex justify-end">
				<button
					class="rounded-lg border border-neutral-300 px-3 py-1.5 text-sm transition hover:bg-neutral-100"
					onclick={() => (open = false)}
				>
					{$t('common.close')}
				</button>
			</div>
		</div>
	{:else}
		<form onsubmit={submit} class="space-y-3">
			<p class="text-sm text-neutral-600 font-medium">{template?.name}</p>
			<label class="block text-sm">
				<span class="mb-1 block text-neutral-600">{$t('migrate.target_workspace')}</span>
				<select
					bind:value={targetWs}
					class="w-full rounded-lg border border-neutral-300 px-3 py-2 text-sm"
				>
					{#each $workspaces as ws (ws.id)}
						<option value={ws.id}>{ws.name}</option>
					{/each}
				</select>
			</label>
			<label class="block text-sm">
				<span class="mb-1 block text-neutral-600">{$t('migrate.target_project')}</span>
				<select
					bind:value={targetProject}
					disabled={projects.length === 0}
					class="w-full rounded-lg border border-neutral-300 px-3 py-2 text-sm disabled:opacity-50"
				>
					{#each projects as p (p.id)}
						<option value={p.id}>{p.name}</option>
					{/each}
				</select>
			</label>
			{#if projects.length === 0}
				<p class="text-xs text-amber-700">{$t('migrate.no_project')}</p>
			{/if}
			<p class="text-xs text-neutral-400">{$t('migrate.overwrite_hint')}</p>
			<div class="flex justify-end gap-2">
				<button
					type="button"
					class="rounded-lg border border-neutral-300 px-3 py-1.5 text-sm transition hover:bg-neutral-100"
					onclick={() => (open = false)}
				>
					{$t('common.cancel')}
				</button>
				<button
					type="submit"
					disabled={!targetProject || busy}
					class="rounded-lg bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white transition hover:bg-indigo-500 disabled:opacity-40"
				>
					{$t('migrate.copy')}
				</button>
			</div>
		</form>
	{/if}
</Modal>

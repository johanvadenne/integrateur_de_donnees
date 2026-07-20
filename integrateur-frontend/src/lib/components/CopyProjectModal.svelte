<script lang="ts">
	/** Copie/migration d'un projet vers un autre workspace (écrase par nom). */
	import { api } from '$lib/api/client';
	import type { Project } from '$lib/api/types';
	import { t } from '$lib/i18n';
	import { currentOrg, workspaces } from '$lib/stores/context';
	import { toast } from '$lib/stores/toast';

	import Modal from './Modal.svelte';

	let {
		open = $bindable(false),
		project
	}: {
		open?: boolean;
		project: Project | null;
	} = $props();

	let targetWs = $state('');
	let busy = $state(false);
	let result = $state<{
		templates_copied: number;
		overwritten: boolean;
		missing_connections: string[];
	} | null>(null);

	// Cibles = workspaces de l'org courante, sauf celui du projet source
	const targets = $derived($workspaces.filter((w) => w.id !== project?.workspace_id));

	$effect(() => {
		if (open) {
			result = null;
			targetWs = targets[0]?.id ?? '';
		}
	});

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!project || !targetWs || busy) return;
		busy = true;
		try {
			result = await api.post(`/api/projects/${project.id}/copy`, {
				target_workspace_id: targetWs
			});
			toast('success', $t('migrate.copied'));
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		} finally {
			busy = false;
		}
	}
</script>

<Modal bind:open title={$t('migrate.copy_project')}>
	{#if !$currentOrg || targets.length === 0}
		<p class="text-sm text-neutral-500">{$t('migrate.no_target')}</p>
	{:else if result}
		<div class="space-y-2 text-sm">
			<p class="text-green-700">
				✓ {result.templates_copied}
				{$t('migrate.templates_copied')}{result.overwritten
					? ` · ${$t('migrate.overwritten')}`
					: ''}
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
			<p class="text-sm text-neutral-600">
				<span class="font-medium">{project?.name}</span> → {$t('migrate.target_workspace')}
			</p>
			<select
				bind:value={targetWs}
				class="w-full rounded-lg border border-neutral-300 px-3 py-2 text-sm"
			>
				{#each targets as ws (ws.id)}
					<option value={ws.id}>{ws.name}</option>
				{/each}
			</select>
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
					disabled={!targetWs || busy}
					class="rounded-lg bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white transition hover:bg-indigo-500 disabled:opacity-40"
				>
					{$t('migrate.copy')}
				</button>
			</div>
		</form>
	{/if}
</Modal>

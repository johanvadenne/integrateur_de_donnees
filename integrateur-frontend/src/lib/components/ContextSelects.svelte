<script lang="ts">
	/**
	 * Sélecteurs organisation / workspace (partagés entre les espaces).
	 * L'option « ＋ … » ouvre la modale de création correspondante.
	 */
	import {
		currentOrg,
		currentWorkspace,
		organizations,
		selectOrg,
		workspaces
	} from '$lib/stores/context';
	import { t } from '$lib/i18n';

	import CreateOrgModal from './CreateOrgModal.svelte';
	import CreateWorkspaceModal from './CreateWorkspaceModal.svelte';

	let orgModal = $state(false);
	let wsModal = $state(false);
</script>

<div class="flex items-center gap-1.5 text-sm">
	{#if $currentOrg?.logo}
		<img
			src={$currentOrg.logo}
			alt="logo"
			class="h-5 w-5 shrink-0 rounded object-contain"
			title={$currentOrg.name}
		/>
	{/if}
	<select
		class="max-w-36 rounded-lg border border-neutral-200 px-2 py-1 text-xs"
		value={$currentOrg?.id}
		onchange={(e) => {
			if (e.currentTarget.value === '__new__') {
				e.currentTarget.value = $currentOrg?.id ?? '';
				orgModal = true;
				return;
			}
			const org = $organizations.find((o) => o.id === e.currentTarget.value);
			if (org) selectOrg(org);
		}}
	>
		{#each $organizations as org (org.id)}
			<option value={org.id}>{org.name}</option>
		{/each}
		<option value="__new__">＋ {$t('context.new_org')}</option>
	</select>

	<span class="text-neutral-300">/</span>

	{#if $currentWorkspace?.color}
		<span
			class="h-2.5 w-2.5 shrink-0 rounded-full"
			style="background:{$currentWorkspace.color}"
			title={$currentWorkspace.name}
		></span>
	{/if}
	<select
		class="max-w-36 rounded-lg border border-neutral-200 px-2 py-1 text-xs"
		value={$currentWorkspace?.id}
		onchange={(e) => {
			if (e.currentTarget.value === '__new__') {
				e.currentTarget.value = $currentWorkspace?.id ?? '';
				wsModal = true;
				return;
			}
			const ws = $workspaces.find((w) => w.id === e.currentTarget.value);
			if (ws) currentWorkspace.set(ws);
		}}
	>
		{#each $workspaces as ws (ws.id)}
			<option value={ws.id}>{ws.name}</option>
		{/each}
		<option value="__new__">＋ {$t('context.new_ws')}</option>
	</select>
</div>

<CreateOrgModal bind:open={orgModal} />
<CreateWorkspaceModal bind:open={wsModal} />

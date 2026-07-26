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
	import { openTabs } from '$lib/stores/tabs';

	import CreateOrgModal from './CreateOrgModal.svelte';
	import CreateWorkspaceModal from './CreateWorkspaceModal.svelte';

	let orgModal = $state(false);
	let wsModal = $state(false);

	// Onglets Studio ouverts pour le workspace sélectionné (retour test 05).
	// Lu dans localStorage → valable depuis n'importe quel espace ; `$openTabs`
	// sert de déclencheur de recalcul quand ils changent dans le Studio.
	const tabCount = $derived.by((): number => {
		const ws = $currentWorkspace?.id;
		void $openTabs;
		if (!ws) return 0;
		try {
			const raw = localStorage.getItem(`studio_tabs:${ws}`);
			return raw ? (JSON.parse(raw) as unknown[]).length : 0;
		} catch {
			return 0;
		}
	});
</script>

<div class="flex items-center gap-1.5 text-sm">
	<select
		class="max-w-40 rounded-lg border border-neutral-200 px-2 py-1 text-sm"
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
		class="max-w-40 rounded-lg border border-neutral-200 px-2 py-1 text-sm"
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

	{#if tabCount > 0}
		<a
			href="/studio"
			class="shrink-0 rounded-full bg-indigo-50 px-2 py-0.5 text-xs font-medium text-indigo-700 transition hover:bg-indigo-100"
			title={$t('context.open_tabs')}
		>
			{tabCount}
			{tabCount > 1 ? $t('context.tabs') : $t('context.tab')}
		</a>
	{/if}
</div>

<CreateOrgModal bind:open={orgModal} />
<CreateWorkspaceModal bind:open={wsModal} />

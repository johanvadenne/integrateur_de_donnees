<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';

	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import { getOpenFlows, openFlows } from '#lib/stores/openFlows.js';

	const tabs = $derived($openFlows.tabs);
	const activePathId = $derived(
		page.url.pathname.startsWith('/flows/') ? (page.params.id ?? null) : null
	);

	let pendingCloseId = $state<string | null>(null);
	let closeConfirmOpen = $state(false);

	const pendingTab = $derived(
		pendingCloseId ? tabs.find((t) => t.id === pendingCloseId) : undefined
	);

	function activate(id: string) {
		if (page.url.pathname === `/flows/${id}`) {
			openFlows.activate(id);
			return;
		}
		openFlows.activate(id);
		void goto(`/flows/${id}`, { reset: false });
	}

	function finishClose(id: string) {
		const wasOnFlow = page.url.pathname === `/flows/${id}`;
		const next = openFlows.close(id);
		if (wasOnFlow) {
			void goto(next ? `/flows/${next}` : '/');
		}
	}

	function closeTab(e: MouseEvent, id: string) {
		e.stopPropagation();
		e.preventDefault();
		const tab = getOpenFlows().tabs.find((t) => t.id === id);
		if (!tab) return;
		if (tab.dirty) {
			pendingCloseId = id;
			closeConfirmOpen = true;
			return;
		}
		finishClose(id);
	}

	function confirmCloseDirty() {
		if (pendingCloseId) finishClose(pendingCloseId);
		closeConfirmOpen = false;
		pendingCloseId = null;
	}

	function cancelCloseDirty() {
		closeConfirmOpen = false;
		pendingCloseId = null;
	}
</script>

{#if tabs.length > 0}
	<div class="tabs" role="toolbar" aria-label="Flux ouverts">
		{#each tabs as tab (tab.id)}
			<div class="tab" class:active={activePathId === tab.id} class:dirty={tab.dirty}>
				<button
					type="button"
					class="tab-main"
					aria-current={activePathId === tab.id ? 'true' : undefined}
					aria-label={tab.dirty ? `${tab.name}, non enregistré` : tab.name}
					title={tab.dirty ? `${tab.name} (non enregistré)` : tab.name}
					onclick={() => activate(tab.id)}
				>
					{#if tab.dirty}
						<span class="dot" aria-hidden="true"></span>
					{/if}
					<span class="label">{tab.name}</span>
				</button>
				<button
					type="button"
					class="close"
					title="Fermer"
					aria-label={`Fermer ${tab.name}`}
					onclick={(e) => closeTab(e, tab.id)}
				>
					×
				</button>
			</div>
		{/each}
	</div>
{/if}

<ConfirmDialog
	open={closeConfirmOpen}
	title="Fermer le flux"
	message={pendingTab
		? `Fermer « ${pendingTab.name} » ? Modifications non enregistrées.`
		: ''}
	confirmLabel="Fermer"
	cancelLabel="Annuler"
	danger
	onconfirm={confirmCloseDirty}
	oncancel={cancelCloseDirty}
/>

<style>
	.tabs {
		display: flex;
		align-items: stretch;
		gap: 0.15rem;
		padding: 0 0.5rem;
		border-bottom: 1px solid var(--line);
		background: color-mix(in srgb, var(--paper-deep) 55%, var(--surface));
		overflow-x: auto;
		min-height: 2.15rem;
		flex-shrink: 0;
	}

	.tab {
		display: flex;
		align-items: center;
		max-width: 14rem;
		border: 1px solid transparent;
		border-bottom: none;
		border-radius: 8px 8px 0 0;
		margin-top: 0.25rem;
		background: transparent;
	}

	.tab.active {
		background: var(--surface);
		border-color: var(--line);
	}

	.tab-main {
		display: flex;
		align-items: center;
		gap: 0.35rem;
		min-width: 0;
		flex: 1;
		border: 0;
		background: transparent;
		padding: 0.35rem 0.25rem 0.4rem 0.65rem;
		cursor: pointer;
		color: var(--ink-muted);
		font-size: 0.82rem;
	}

	.tab.active .tab-main {
		color: var(--ink);
		font-weight: 600;
	}

	.label {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.dot {
		width: 0.4rem;
		height: 0.4rem;
		border-radius: 999px;
		background: var(--accent);
		flex-shrink: 0;
	}

	.close {
		border: 0;
		background: transparent;
		color: var(--ink-muted);
		cursor: pointer;
		padding: 0.2rem 0.45rem;
		font-size: 1rem;
		line-height: 1;
		border-radius: 6px;
	}

	.close:hover {
		color: var(--ink);
		background: color-mix(in srgb, var(--ink) 8%, transparent);
	}
</style>

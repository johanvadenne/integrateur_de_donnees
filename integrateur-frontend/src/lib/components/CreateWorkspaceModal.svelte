<script lang="ts">
	/** Modale de création d'un workspace dans l'organisation courante. */
	import type { Workspace } from '$lib/api/types';
	import { t } from '$lib/i18n';
	import { createWorkspace } from '$lib/stores/context';
	import { toast } from '$lib/stores/toast';

	import Modal from './Modal.svelte';

	let {
		open = $bindable(false),
		oncreated
	}: {
		open?: boolean;
		oncreated?: (workspace: Workspace) => void;
	} = $props();

	let name = $state('');
	let busy = $state(false);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!name.trim() || busy) return;
		busy = true;
		try {
			const workspace = await createWorkspace(name.trim());
			if (workspace) {
				toast('success', $t('context.ws_created'));
				oncreated?.(workspace);
			}
			name = '';
			open = false;
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		} finally {
			busy = false;
		}
	}
</script>

<Modal bind:open title={$t('modal.new_workspace')}>
	<form onsubmit={submit} class="space-y-3">
		<label class="block text-sm">
			<span class="mb-1 block text-neutral-600">{$t('modal.name')}</span>
			<input
				type="text"
				bind:value={name}
				placeholder={$t('context.new_ws')}
				class="w-full rounded-lg border border-neutral-300 px-3 py-2 text-sm focus:border-neutral-500 focus:outline-none"
			/>
		</label>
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
				disabled={!name.trim() || busy}
				class="rounded-lg bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white transition hover:bg-indigo-500 disabled:opacity-40"
			>
				{$t('common.create')}
			</button>
		</div>
	</form>
</Modal>

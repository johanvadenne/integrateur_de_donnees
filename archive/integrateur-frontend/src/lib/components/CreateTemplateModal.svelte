<script lang="ts">
	/** Modale de création d'un template dans un projet donné. */
	import { api } from '$lib/api/client';
	import type { Template } from '$lib/api/types';
	import { t } from '$lib/i18n';
	import { toast } from '$lib/stores/toast';

	import Modal from './Modal.svelte';

	let {
		open = $bindable(false),
		projectId,
		oncreated
	}: {
		open?: boolean;
		projectId: string | undefined;
		oncreated?: (template: Template) => void;
	} = $props();

	let name = $state('');
	let description = $state('');
	let busy = $state(false);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!projectId || !name.trim() || busy) return;
		busy = true;
		try {
			const template = await api.post<Template>(`/api/projects/${projectId}/templates`, {
				name: name.trim(),
				description: description.trim() || undefined
			});
			oncreated?.(template);
			name = '';
			description = '';
			open = false;
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		} finally {
			busy = false;
		}
	}
</script>

<Modal bind:open title={$t('modal.new_template')}>
	<form onsubmit={submit} class="space-y-3">
		<label class="block text-sm">
			<span class="mb-1 block text-neutral-600">{$t('modal.name')}</span>
			<input
				type="text"
				bind:value={name}
				placeholder={$t('templates.new_placeholder')}
				class="w-full rounded-lg border border-neutral-300 px-3 py-2 text-sm focus:border-neutral-500 focus:outline-none"
			/>
		</label>
		<label class="block text-sm">
			<span class="mb-1 block text-neutral-600">{$t('modal.description')}</span>
			<textarea
				bind:value={description}
				rows="2"
				class="w-full rounded-lg border border-neutral-300 px-3 py-2 text-sm focus:border-neutral-500 focus:outline-none"
			></textarea>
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

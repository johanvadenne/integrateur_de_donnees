<script lang="ts">
	/**
	 * Partage d'un template (T-031) : accès explicites, ajout par email,
	 * changement de droit, retrait. Les droits s'ajoutent au rôle workspace
	 * (jamais en dessous). Ouvrable depuis la barre d'outils de l'éditeur.
	 */
	import { api } from '$lib/api/client';
	import type { TemplateMember } from '$lib/api/types';
	import { t } from '$lib/i18n';
	import { user } from '$lib/stores/auth';
	import { toast } from '$lib/stores/toast';
	import Modal from './Modal.svelte';

	let { templateId, open = $bindable(false) }: { templateId: string; open?: boolean } = $props();

	let members = $state<TemplateMember[]>([]);
	let email = $state('');
	let permission = $state('editor');
	let error = $state<string | null>(null);
	const permissions = ['owner', 'editor', 'viewer'];

	// (Re)charge à chaque ouverture.
	$effect(() => {
		if (open && templateId) load();
	});

	async function load() {
		error = null;
		try {
			members = await api.get<TemplateMember[]>(`/api/templates/${templateId}/permissions`);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	async function add(event: SubmitEvent) {
		event.preventDefault();
		if (!email.trim()) return;
		try {
			await api.post(`/api/templates/${templateId}/permissions`, {
				email: email.trim(),
				permission
			});
			email = '';
			toast('success', $t('share.added'));
			await load();
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	async function change(member: TemplateMember, next: string) {
		try {
			await api.put(`/api/templates/${templateId}/permissions/${member.user_id}`, {
				permission: next
			});
			toast('success', $t('share.role_updated'));
			await load();
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	async function remove(member: TemplateMember) {
		if (!confirm($t('share.confirm_remove'))) return;
		try {
			await api.delete(`/api/templates/${templateId}/permissions/${member.user_id}`);
			toast('info', $t('share.removed'));
			await load();
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	const permLabel = (p: string) => $t(`share.perm_${p}`);
</script>

<Modal bind:open title={$t('share.title')}>
	<p class="mb-3 text-xs text-neutral-500">{$t('share.subtitle')}</p>

	{#if error}
		<p class="mb-3 rounded-lg bg-red-50 px-3 py-2 text-xs text-red-700">{error}</p>
	{/if}

	<ul class="mb-3 divide-y divide-neutral-100 rounded-lg border border-neutral-200">
		{#each members as member (member.user_id)}
			<li class="flex items-center gap-2 px-3 py-2 text-sm">
				<div class="min-w-0 flex-1">
					<p class="truncate font-medium">
						{member.display_name}
						{#if member.user_id === $user?.id}
							<span class="text-xs font-normal text-neutral-400">({$t('members.you')})</span>
						{/if}
					</p>
					<p class="truncate text-xs text-neutral-400">{member.email}</p>
				</div>
				<select
					value={member.permission}
					onchange={(e) => change(member, e.currentTarget.value)}
					class="rounded-lg border border-neutral-200 px-2 py-1 text-xs"
				>
					{#each permissions as p (p)}
						<option value={p}>{permLabel(p)}</option>
					{/each}
				</select>
				<button
					class="text-neutral-300 hover:text-red-500"
					title={$t('common.delete')}
					onclick={() => remove(member)}
				>
					✕
				</button>
			</li>
		{:else}
			<li class="px-3 py-3 text-center text-xs text-neutral-400">{$t('share.empty')}</li>
		{/each}
	</ul>

	<form onsubmit={add} class="flex gap-2">
		<input
			type="email"
			bind:value={email}
			placeholder={$t('share.email_placeholder')}
			class="min-w-0 flex-1 rounded-lg border border-neutral-300 px-3 py-1.5 text-sm focus:border-neutral-500 focus:outline-none"
		/>
		<select bind:value={permission} class="rounded-lg border border-neutral-300 px-2 py-1.5 text-sm">
			{#each permissions as p (p)}
				<option value={p}>{permLabel(p)}</option>
			{/each}
		</select>
		<button
			type="submit"
			class="rounded-lg bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white transition hover:bg-indigo-500"
		>
			{$t('share.add')}
		</button>
	</form>
	<p class="mt-2 text-xs text-neutral-400">{$t('share.hint')}</p>
</Modal>

<script lang="ts">
	/** Membres du workspace : ajout (depuis l'org), changement de rôle, retrait. */
	import { api } from '$lib/api/client';
	import type { Member } from '$lib/api/types';
	import { t } from '$lib/i18n';
	import { currentWorkspace } from '$lib/stores/context';
	import { user } from '$lib/stores/auth';
	import { toast } from '$lib/stores/toast';

	let members = $state<Member[]>([]);
	let error = $state<string | null>(null);
	let email = $state('');
	let role = $state('editor');

	const wsId = $derived($currentWorkspace?.id);
	const roles = ['admin', 'editor', 'viewer'];

	$effect(() => {
		if (wsId) load(wsId);
	});

	async function load(id: string) {
		error = null;
		try {
			members = await api.get<Member[]>(`/api/workspaces/${id}/members`);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	async function add(event: SubmitEvent) {
		event.preventDefault();
		if (!wsId || !email.trim()) return;
		try {
			await api.post(`/api/workspaces/${wsId}/members`, { email: email.trim(), role });
			email = '';
			toast('success', $t('members.added'));
			await load(wsId);
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	async function changeRole(member: Member, next: string) {
		if (!wsId) return;
		try {
			await api.put(`/api/workspaces/${wsId}/members/${member.user_id}`, { role: next });
			toast('success', $t('members.role_updated'));
			await load(wsId);
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	async function remove(member: Member) {
		if (!wsId || !confirm($t('members.confirm_remove'))) return;
		try {
			await api.delete(`/api/workspaces/${wsId}/members/${member.user_id}`);
			toast('info', $t('members.removed'));
			await load(wsId);
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}
</script>

<div class="mx-auto max-w-5xl space-y-4">
	<div>
		<h1 class="text-xl font-semibold">{$t('nav.members')}</h1>
		<p class="mt-0.5 text-sm text-neutral-500">{$t('members.subtitle')}</p>
	</div>

	{#if error}
		<p class="rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p>
	{/if}

	<div class="overflow-hidden rounded-xl border border-neutral-200 bg-white">
		<table class="w-full text-sm">
			<thead>
				<tr class="border-b border-neutral-100 text-left text-xs text-neutral-400 uppercase">
					<th class="px-4 py-2">{$t('auth.display_name')}</th>
					<th class="px-4 py-2">{$t('members.role')}</th>
					<th class="px-4 py-2">{$t('members.joined')}</th>
					<th class="px-4 py-2"></th>
				</tr>
			</thead>
			<tbody>
				{#each members as member (member.user_id)}
					<tr class="border-b border-neutral-50">
						<td class="px-4 py-2">
							<p class="font-medium">
								{member.display_name}
								{#if member.user_id === $user?.id}
									<span class="text-xs font-normal text-neutral-400">({$t('members.you')})</span>
								{/if}
							</p>
							<p class="text-xs text-neutral-400">{member.email}</p>
						</td>
						<td class="px-4 py-2">
							<select
								value={member.role}
								onchange={(e) => changeRole(member, e.currentTarget.value)}
								class="rounded-lg border border-neutral-200 px-2 py-1 text-xs"
							>
								{#each roles as r (r)}
									<option value={r}>{r}</option>
								{/each}
							</select>
						</td>
						<td class="px-4 py-2 text-xs text-neutral-400">
							{new Date(member.joined_at).toLocaleDateString()}
						</td>
						<td class="px-4 py-2 text-right">
							{#if member.user_id !== $user?.id}
								<button
									class="text-neutral-300 hover:text-red-500"
									title={$t('common.delete')}
									onclick={() => remove(member)}
								>
									✕
								</button>
							{/if}
						</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>

	<form onsubmit={add} class="flex gap-2 rounded-xl border border-neutral-200 bg-white p-3">
		<input
			type="email"
			bind:value={email}
			placeholder={$t('members.email_placeholder')}
			class="flex-1 rounded-lg border border-neutral-300 px-3 py-1.5 text-sm focus:border-neutral-500 focus:outline-none"
		/>
		<select bind:value={role} class="rounded-lg border border-neutral-300 px-2 py-1.5 text-sm">
			{#each roles as r (r)}
				<option value={r}>{r}</option>
			{/each}
		</select>
		<button
			type="submit"
			class="rounded-lg bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white transition hover:bg-indigo-500"
		>
			{$t('members.add')}
		</button>
	</form>
	<p class="text-xs text-neutral-400">{$t('members.add_hint')}</p>
</div>

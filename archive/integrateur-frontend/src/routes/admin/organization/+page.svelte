<script lang="ts">
	/** Paramètres de l'organisation : nom, workspaces, membres. */
	import { api } from '$lib/api/client';
	import type { Member, Workspace } from '$lib/api/types';
	import CreateOrgModal from '$lib/components/CreateOrgModal.svelte';
	import CreateWorkspaceModal from '$lib/components/CreateWorkspaceModal.svelte';
	import { t } from '$lib/i18n';
	import {
		currentOrg,
		currentWorkspace,
		organizations,
		selectOrg,
		workspaces
	} from '$lib/stores/context';
	import { toast } from '$lib/stores/toast';

	let orgName = $state('');
	let members = $state<Member[]>([]);
	let error = $state<string | null>(null);

	let wsModal = $state(false);
	let orgModal = $state(false);
	let inviteEmail = $state('');
	let inviteRole = $state('member');

	const orgId = $derived($currentOrg?.id);

	$effect(() => {
		const org = $currentOrg;
		if (!org) return;
		orgName = org.name;
		loadMembers(org.id);
	});

	async function loadMembers(id: string) {
		error = null;
		try {
			members = await api.get<Member[]>(`/api/organizations/${id}/members`);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	async function renameOrg() {
		if (!orgId || !orgName.trim() || orgName === $currentOrg?.name) return;
		try {
			const updated = await api.put<{ id: string; name: string }>(`/api/organizations/${orgId}`, {
				name: orgName.trim()
			});
			organizations.update((list) =>
				list.map((o) => (o.id === updated.id ? { ...o, name: updated.name } : o))
			);
			currentOrg.update((o) => (o ? { ...o, name: updated.name } : o));
			toast('success', $t('set.saved'));
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	async function invite(event: SubmitEvent) {
		event.preventDefault();
		if (!orgId || !inviteEmail.trim()) return;
		try {
			await api.post(`/api/organizations/${orgId}/members`, {
				email: inviteEmail.trim(),
				role: inviteRole
			});
			inviteEmail = '';
			toast('success', $t('members.added'));
			await loadMembers(orgId);
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	async function changeRole(member: Member, role: string) {
		if (!orgId) return;
		try {
			await api.put(`/api/organizations/${orgId}/members/${member.user_id}`, { role });
			toast('success', $t('members.role_updated'));
			await loadMembers(orgId);
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	async function remove(member: Member) {
		if (!orgId || !confirm($t('members.confirm_remove'))) return;
		try {
			await api.delete(`/api/organizations/${orgId}/members/${member.user_id}`);
			toast('info', $t('members.removed'));
			await loadMembers(orgId);
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	function switchWorkspace(ws: Workspace) {
		currentWorkspace.set(ws);
	}

	/** Logo d'organisation : fichiers jusqu'à 10 Mo acceptés (retour test),
	 * redimensionnés côté client (256 px max) avant envoi. */
	async function onLogoFile(event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		input.value = '';
		if (!file || !orgId) return;
		if (file.size > 10_000_000) {
			toast('error', $t('org.logo_too_big'));
			return;
		}
		try {
			const dataUrl = await downscaleImage(file, 256);
			await setLogo(dataUrl);
		} catch {
			toast('error', $t('import.failed'));
		}
	}

	/** Réduit une image à `max` px de côté et renvoie une data URL PNG légère. */
	function downscaleImage(file: File, max: number): Promise<string> {
		return new Promise((resolve, reject) => {
			const url = URL.createObjectURL(file);
			const img = new Image();
			img.onload = () => {
				URL.revokeObjectURL(url);
				const scale = Math.min(1, max / Math.max(img.width, img.height));
				const canvas = document.createElement('canvas');
				canvas.width = Math.max(1, Math.round(img.width * scale));
				canvas.height = Math.max(1, Math.round(img.height * scale));
				const ctx = canvas.getContext('2d');
				if (!ctx) return reject(new Error('canvas'));
				ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
				resolve(canvas.toDataURL('image/png'));
			};
			img.onerror = () => {
				URL.revokeObjectURL(url);
				reject(new Error('image illisible'));
			};
			img.src = url;
		});
	}

	async function setLogo(logo: string) {
		if (!orgId) return;
		try {
			await api.put(`/api/organizations/${orgId}`, { logo });
			const value = logo || null;
			organizations.update((list) =>
				list.map((o) => (o.id === orgId ? { ...o, logo: value } : o))
			);
			currentOrg.update((o) => (o ? { ...o, logo: value } : o));
			toast('success', $t('set.saved'));
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	/** Couleur d'un workspace (retour test). */
	async function setWorkspaceColor(ws: Workspace, color: string) {
		try {
			await api.put(`/api/workspaces/${ws.id}`, { color });
			workspaces.update((list) => list.map((w) => (w.id === ws.id ? { ...w, color } : w)));
			currentWorkspace.update((w) => (w?.id === ws.id ? { ...w, color } : w));
			toast('success', $t('set.saved'));
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}
</script>

<div class="mx-auto max-w-5xl space-y-6">
	<div>
		<h1 class="text-xl font-semibold">{$t('nav.organization')}</h1>
	</div>

	{#if error}
		<p class="rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p>
	{/if}

	<!-- Nom + logo de l'organisation -->
	<section class="space-y-3 rounded-xl border border-neutral-200 bg-white p-4">
		<label class="block text-sm">
			<span class="mb-1 block font-medium text-neutral-600">{$t('org.name')}</span>
			<div class="flex gap-2">
				<input
					type="text"
					bind:value={orgName}
					class="flex-1 rounded-lg border border-neutral-300 px-3 py-1.5 text-sm focus:border-neutral-500 focus:outline-none"
				/>
				<button
					class="rounded-lg border border-neutral-300 px-3 py-1.5 text-sm transition hover:bg-neutral-50 disabled:opacity-40"
					disabled={!orgName.trim() || orgName === $currentOrg?.name}
					onclick={renameOrg}
				>
					{$t('common.rename')}
				</button>
			</div>
		</label>
		<div class="flex items-center gap-3 text-sm">
			<span class="font-medium text-neutral-600">{$t('org.logo')}</span>
			{#if $currentOrg?.logo}
				<img
					src={$currentOrg.logo}
					alt="logo"
					class="h-9 w-9 rounded-lg border border-neutral-200 object-contain"
				/>
			{:else}
				<span
					class="flex h-9 w-9 items-center justify-center rounded-lg border border-dashed border-neutral-300 text-neutral-300"
				>
					◆
				</span>
			{/if}
			<label
				class="cursor-pointer rounded-lg border border-neutral-300 px-3 py-1.5 text-sm transition hover:bg-neutral-50"
			>
				{$t('org.logo_upload')}
				<input type="file" accept="image/*" class="hidden" onchange={onLogoFile} />
			</label>
			{#if $currentOrg?.logo}
				<button class="text-xs text-neutral-400 hover:text-red-500" onclick={() => setLogo('')}>
					{$t('common.delete')}
				</button>
			{/if}
			<span class="text-xs text-neutral-400">{$t('org.logo_hint')}</span>
		</div>
	</section>

	<!-- Workspaces -->
	<section class="rounded-xl border border-neutral-200 bg-white p-4">
		<h2 class="mb-3 text-sm font-medium">Workspaces</h2>
		<ul class="mb-3 divide-y divide-neutral-50">
			{#each $workspaces as ws (ws.id)}
				<li class="flex items-center justify-between py-1.5 text-sm">
					<span class="flex items-center gap-2">
						<input
							type="color"
							value={ws.color ?? '#94a3b8'}
							onchange={(e) => setWorkspaceColor(ws, e.currentTarget.value)}
							title={$t('ws.color')}
							class="h-5 w-5 cursor-pointer rounded border border-neutral-200"
						/>
						{ws.name}
					</span>
					{#if $currentWorkspace?.id === ws.id}
						<span class="rounded-full bg-neutral-100 px-2 py-0.5 text-xs text-neutral-500">
							{$t('common.active')}
						</span>
					{:else}
						<button
							class="text-xs text-neutral-500 hover:underline"
							onclick={() => switchWorkspace(ws)}
						>
							{$t('common.switch')}
						</button>
					{/if}
				</li>
			{/each}
		</ul>
		<button
			class="w-full rounded-lg border border-neutral-200 px-3 py-1.5 text-sm text-neutral-600 transition hover:border-neutral-300 hover:bg-neutral-50"
			onclick={() => (wsModal = true)}
		>
			＋ {$t('modal.new_workspace')}
		</button>
	</section>

	<!-- Membres de l'organisation -->
	<section class="rounded-xl border border-neutral-200 bg-white p-4">
		<h2 class="text-sm font-medium">{$t('nav.members')}</h2>
		<p class="mt-0.5 mb-3 text-xs text-neutral-400">{$t('members.subtitle')}</p>
		<ul class="mb-3 divide-y divide-neutral-50">
			{#each members as member (member.user_id)}
				<li class="flex items-center gap-2 py-1.5 text-sm">
					<div class="min-w-0 flex-1">
						<p class="truncate font-medium">{member.display_name}</p>
						<p class="truncate text-xs text-neutral-400">{member.email}</p>
					</div>
					{#if member.role === 'owner'}
						<span class="rounded-full bg-neutral-100 px-2 py-0.5 text-xs text-neutral-500"
							>owner</span
						>
					{:else}
						<select
							value={member.role}
							onchange={(e) => changeRole(member, e.currentTarget.value)}
							class="rounded-lg border border-neutral-200 px-2 py-1 text-xs"
						>
							<option value="admin">admin</option>
							<option value="member">member</option>
						</select>
						<button
							class="text-neutral-300 hover:text-red-500"
							title={$t('common.delete')}
							onclick={() => remove(member)}
						>
							✕
						</button>
					{/if}
				</li>
			{/each}
		</ul>
		<form onsubmit={invite} class="flex gap-2">
			<input
				type="email"
				bind:value={inviteEmail}
				placeholder={$t('members.email_placeholder')}
				class="flex-1 rounded-lg border border-neutral-300 px-3 py-1.5 text-sm focus:border-neutral-500 focus:outline-none"
			/>
			<select
				bind:value={inviteRole}
				class="rounded-lg border border-neutral-300 px-2 py-1.5 text-sm"
			>
				<option value="admin">admin</option>
				<option value="member">member</option>
			</select>
			<button
				type="submit"
				class="rounded-lg bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white transition hover:bg-indigo-500"
			>
				{$t('members.add')}
			</button>
		</form>
		<p class="mt-1.5 text-xs text-neutral-400">{$t('members.add_hint')}</p>
	</section>

	<!-- Créer une nouvelle organisation -->
	<section class="rounded-xl border border-dashed border-neutral-300 p-4">
		<button
			class="w-full rounded-lg border border-neutral-300 px-3 py-1.5 text-sm font-medium transition hover:bg-neutral-50"
			onclick={() => (orgModal = true)}
		>
			＋ {$t('modal.new_org')}
		</button>
	</section>
</div>

<CreateWorkspaceModal bind:open={wsModal} />
<CreateOrgModal bind:open={orgModal} />

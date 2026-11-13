<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { onMount } from 'svelte';

	import { apiFetch } from '#lib/api/client.js';
	import type { EnvMember, PermissionGrant, ResourceRef, UserPublic } from '#lib/api/types.js';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import { user } from '#lib/stores/auth.js';
	import { environment, selectEnvironment } from '#lib/stores/context.js';

	type Section = 'profile' | 'members' | 'branches' | 'permissions';
	type ConfirmState = {
		title: string;
		message: string;
		confirmLabel: string;
		action: () => Promise<void>;
	} | null;

	let members = $state<EnvMember[]>([]);
	let resources = $state<ResourceRef[]>([]);
	let grants = $state<PermissionGrant[]>([]);
	let profile = $state<UserPublic | null>(null);
	let error = $state<string | null>(null);
	let message = $state<string | null>(null);
	let inviteEmail = $state('');
	let inviteRole = $state<'member' | 'admin'>('member');
	let selectedUserId = $state<string>('');
	let busy = $state(false);
	let section = $state<Section>('profile');
	let confirmDialog = $state<ConfirmState>(null);
	let confirmBusy = $state(false);
	let pwdSaving = $state(false);
	let currentPassword = $state('');
	let newPassword = $state('');
	let confirmPassword = $state('');

	const isAdmin = $derived($environment?.role === 'admin');
	const memberTargets = $derived(members.filter((m) => m.role !== 'admin'));
	const branches = $derived(resources.filter((r) => r.kind === 'branch'));

	const roleLabel = $derived.by(() => {
		const role = $environment?.role?.toLowerCase() ?? '';
		if (role === 'owner') return 'Propriétaire';
		if (role === 'admin') return 'Administrateur';
		if (role === 'member') return 'Membre';
		if (role === 'editor') return 'Éditeur';
		if (role === 'viewer') return 'Lecteur';
		return $environment?.role || 'Non défini';
	});

	const nav = $derived.by(() => {
		const items: { id: Section; label: string }[] = [{ id: 'profile', label: 'Profil' }];
		if (isAdmin) {
			items.push(
				{ id: 'members', label: 'Membres' },
				{ id: 'branches', label: 'Branches' },
				{ id: 'permissions', label: 'Droits' }
			);
		}
		return items;
	});

	onMount(async () => {
		if (!$user) {
			goto('/login');
			return;
		}
		if (!$environment) {
			goto('/onboarding');
			return;
		}
		if (page.url.searchParams.get('section') === 'connections') {
			goto('/', { replace: true });
			return;
		}
		const requested = page.url.searchParams.get('section') as Section | null;
		const allowed: Section[] = isAdmin
			? ['profile', 'members', 'branches', 'permissions']
			: ['profile'];
		if (requested && allowed.includes(requested)) {
			section = requested;
		} else {
			section = 'profile';
		}
		await loadProfile();
		if (isAdmin) await reloadAdmin();
	});

	async function loadProfile() {
		try {
			profile = await apiFetch<UserPublic>('/api/users/me');
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
			profile = $user;
		}
	}

	async function reloadAdmin() {
		if (!$environment) return;
		error = null;
		try {
			[members, resources, grants] = await Promise.all([
				apiFetch<EnvMember[]>(`/api/environments/${$environment.id}/members`),
				apiFetch<ResourceRef[]>(`/api/environments/${$environment.id}/resources`),
				apiFetch<PermissionGrant[]>(`/api/environments/${$environment.id}/permissions`)
			]);
			if (!selectedUserId) {
				const firstMember = members.find((m) => m.role !== 'admin');
				selectedUserId = firstMember?.user_id ?? '';
			}
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	function setSection(id: Section) {
		section = id;
		message = null;
		error = null;
		goto(`/settings?section=${id}`, { replace: true, reset: false });
	}

	async function changePassword(e: Event) {
		e.preventDefault();
		message = null;
		error = null;
		if (newPassword.length < 10) {
			error = 'Le nouveau mot de passe doit contenir au moins 10 caractères.';
			return;
		}
		if (newPassword !== confirmPassword) {
			error = 'La confirmation ne correspond pas.';
			return;
		}
		pwdSaving = true;
		try {
			await apiFetch('/api/users/me/password', {
				method: 'PUT',
				body: JSON.stringify({
					current_password: currentPassword,
					new_password: newPassword
				})
			});
			currentPassword = '';
			newPassword = '';
			confirmPassword = '';
			message = 'Mot de passe mis à jour.';
		} catch (err) {
			error = err instanceof Error ? err.message : String(err);
		} finally {
			pwdSaving = false;
		}
	}

	async function invite(event: SubmitEvent) {
		event.preventDefault();
		if (!$environment) return;
		busy = true;
		error = null;
		try {
			await apiFetch(`/api/environments/${$environment.id}/members`, {
				method: 'POST',
				body: JSON.stringify({ email: inviteEmail, role: inviteRole })
			});
			inviteEmail = '';
			await reloadAdmin();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}

	async function setRole(userId: string, role: string) {
		if (!$environment) return;
		try {
			await apiFetch(`/api/environments/${$environment.id}/members/${userId}`, {
				method: 'PUT',
				body: JSON.stringify({ role })
			});
			if ($environment && userId === $user?.id) {
				selectEnvironment({ ...$environment, role });
			}
			await reloadAdmin();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	function askConfirm(state: ConfirmState) {
		confirmDialog = state;
	}

	async function runConfirm() {
		if (!confirmDialog) return;
		confirmBusy = true;
		try {
			await confirmDialog.action();
			confirmDialog = null;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
			confirmDialog = null;
		} finally {
			confirmBusy = false;
		}
	}

	function removeMember(userId: string) {
		if (!$environment) return;
		const envId = $environment.id;
		askConfirm({
			title: 'Retirer le membre',
			message: 'Retirer ce membre de l’environnement ?',
			confirmLabel: 'Retirer',
			action: async () => {
				await apiFetch(`/api/environments/${envId}/members/${userId}`, {
					method: 'DELETE'
				});
				await reloadAdmin();
			}
		});
	}

	function grantFor(resourceId: string): PermissionGrant | undefined {
		return grants.find((g) => g.user_id === selectedUserId && g.resource_id === resourceId);
	}

	async function toggle(
		resource: ResourceRef,
		field: 'can_read' | 'can_write',
		value: boolean
	) {
		if (!$environment || !selectedUserId) return;
		const current = grantFor(resource.id);
		let can_read = current?.can_read ?? false;
		let can_write = current?.can_write ?? false;
		if (field === 'can_write') {
			can_write = value;
			if (value) can_read = true;
		} else {
			can_read = value;
			if (!value) can_write = false;
		}
		try {
			await apiFetch(`/api/environments/${$environment.id}/permissions`, {
				method: 'PUT',
				body: JSON.stringify({
					user_id: selectedUserId,
					kind: resource.kind,
					resource_id: resource.id,
					can_read,
					can_write
				})
			});
			await reloadAdmin();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	function deleteBranch(branch: ResourceRef) {
		askConfirm({
			title: 'Supprimer la branche',
			message: `Supprimer « ${branch.name} » et tout son contenu ? Cette action est définitive.`,
			confirmLabel: 'Supprimer',
			action: async () => {
				await apiFetch(`/api/branches/${branch.id}`, { method: 'DELETE' });
				await reloadAdmin();
			}
		});
	}
</script>

{#if $user && $environment}
	<div class="app">
		{#if error}
			<p class="banner-error" role="alert">{error}</p>
		{/if}
		{#if message}
			<p class="banner-ok">{message}</p>
		{/if}

		<div class="workspace">
			<aside class="sidebar">
				<p class="nav-title">Paramètres</p>
				<nav>
					{#each nav as item}
						<button
							type="button"
							class:active={section === item.id}
							onclick={() => setSection(item.id)}
						>
							{item.label}
						</button>
					{/each}
				</nav>
			</aside>

			<section class="main">
				{#if section === 'profile'}
					<h1>Profil</h1>
					{#if profile}
						<div class="profile-card">
							<dl>
								<div>
									<dt>Nom affiché</dt>
									<dd>{profile.display_name}</dd>
								</div>
								<div>
									<dt>Adresse e-mail</dt>
									<dd>{profile.email}</dd>
								</div>
								<div>
									<dt>Statut de droit</dt>
									<dd>
										{roleLabel}
										<span class="env">· {$environment.name}</span>
									</dd>
								</div>
							</dl>
						</div>

						<div class="profile-card">
							<h2>Changer le mot de passe</h2>
							<form class="pwd-form" onsubmit={changePassword}>
								<label>
									Mot de passe actuel
									<input
										type="password"
										autocomplete="current-password"
										bind:value={currentPassword}
										required
									/>
								</label>
								<label>
									Nouveau mot de passe
									<input
										type="password"
										autocomplete="new-password"
										bind:value={newPassword}
										required
									/>
								</label>
								<label>
									Confirmer
									<input
										type="password"
										autocomplete="new-password"
										bind:value={confirmPassword}
										required
									/>
								</label>
								<button type="submit" disabled={pwdSaving}>
									{pwdSaving ? 'Enregistrement…' : 'Mettre à jour'}
								</button>
							</form>
						</div>
					{/if}
				{:else if !isAdmin}
					<p class="lead">Section réservée aux administrateurs.</p>
				{:else if section === 'members'}
					<h1>Membres</h1>
					<p class="lead">
						Un environnement a au moins un admin aux droits absolus. Les membres reçoivent des
						droits lecture / modification sur les ressources.
					</p>

					<form class="invite" onsubmit={invite}>
						<label class="sr-only" for="invite-email">E-mail du membre</label>
						<input
							id="invite-email"
							type="email"
							required
							bind:value={inviteEmail}
							placeholder="email@exemple.fr"
							autocomplete="email"
						/>
						<label class="sr-only" for="invite-role">Rôle</label>
						<select id="invite-role" bind:value={inviteRole}>
							<option value="member">Membre</option>
							<option value="admin">Admin</option>
						</select>
						<button type="submit" disabled={busy}>Ajouter</button>
					</form>

					<ul class="cards">
						{#each members as member}
							<li>
								<div>
									<strong>{member.display_name}</strong>
									<span class="meta">{member.email}</span>
								</div>
								<div class="row-actions">
									<select
										value={member.role}
										onchange={(e) =>
											setRole(
												member.user_id,
												(e.currentTarget as HTMLSelectElement).value
											)}
									>
										<option value="admin">Admin</option>
										<option value="member">Membre</option>
									</select>
									<button
										type="button"
										class="danger"
										onclick={() => removeMember(member.user_id)}>Retirer</button
									>
								</div>
							</li>
						{/each}
					</ul>
				{:else if section === 'branches'}
					<h1>Branches</h1>
					<p class="lead">
						Suppression réservée aux administrateurs. Cascades projets et dossiers.
					</p>
					{#if branches.length === 0}
						<p class="muted">Aucune branche.</p>
					{:else}
						<ul class="cards">
							{#each branches as branch}
								<li>
									<div>
										<strong>{branch.name}</strong>
										<span class="meta">{branch.path}</span>
									</div>
									<button
										type="button"
										class="danger"
										onclick={() => deleteBranch(branch)}>Supprimer</button
									>
								</li>
							{/each}
						</ul>
					{/if}
				{:else}
					<h1>Droits lecture / modification</h1>
					{#if memberTargets.length === 0}
						<p class="lead">
							Ajoutez un membre (non admin) pour lui attribuer des droits ciblés.
						</p>
					{:else}
						<label class="picker">
							<span>Membre</span>
							<select bind:value={selectedUserId}>
								{#each memberTargets as m}
									<option value={m.user_id}>{m.display_name} ({m.email})</option>
								{/each}
							</select>
						</label>

						<table>
							<thead>
								<tr>
									<th>Ressource</th>
									<th>Contenu</th>
									<th>Lecture</th>
									<th>Modification</th>
								</tr>
							</thead>
							<tbody>
								{#each resources as resource}
									{@const g = grantFor(resource.id)}
									<tr>
										<td>
											<span class="kind">{resource.kind}</span>
											{resource.path}
										</td>
										<td class="content-count">
											{#if resource.child_count != null}
												{resource.child_count}
												{resource.child_label ?? ''}
											{:else}
												—
											{/if}
										</td>
										<td>
											<input
												type="checkbox"
												aria-label={`${resource.path} — lecture`}
												checked={g?.can_read ?? false}
												onchange={(e) =>
													toggle(
														resource,
														'can_read',
														(e.currentTarget as HTMLInputElement).checked
													)}
											/>
										</td>
										<td>
											<input
												type="checkbox"
												aria-label={`${resource.path} — modification`}
												checked={g?.can_write ?? false}
												onchange={(e) =>
													toggle(
														resource,
														'can_write',
														(e.currentTarget as HTMLInputElement).checked
													)}
											/>
										</td>
									</tr>
								{/each}
							</tbody>
						</table>
					{/if}
				{/if}
			</section>
		</div>
	</div>

	<ConfirmDialog
		open={!!confirmDialog}
		title={confirmDialog?.title ?? ''}
		message={confirmDialog?.message ?? ''}
		confirmLabel={confirmBusy ? '…' : (confirmDialog?.confirmLabel ?? 'Confirmer')}
		danger
		onconfirm={() => {
			if (!confirmBusy) void runConfirm();
		}}
		oncancel={() => {
			if (!confirmBusy) confirmDialog = null;
		}}
	/>
{/if}

<style>
	.app {
		position: absolute;
		inset: 0;
		width: 100%;
		display: flex;
		flex-direction: column;
		overflow: hidden;
		background: var(--paper);
	}

	.ghost {
		background: transparent !important;
	}

	.banner-error,
	.banner-ok {
		margin: 0;
		padding: 0.55rem 1.25rem;
	}

	.banner-error {
		background: color-mix(in srgb, var(--danger) 12%, white);
		color: var(--danger);
	}

	.banner-ok {
		background: color-mix(in srgb, var(--accent) 12%, white);
		color: var(--accent-hover);
	}

	.workspace {
		flex: 1;
		display: grid;
		grid-template-columns: minmax(12rem, 15rem) minmax(0, 1fr);
		min-height: 0;
		overflow: hidden;
	}

	.sidebar {
		border-right: 1px solid var(--line);
		background: color-mix(in srgb, var(--paper-deep) 55%, var(--surface));
		padding: 1rem 0.7rem;
		display: flex;
		flex-direction: column;
		gap: 0.65rem;
		min-height: 0;
		overflow: auto;
		align-self: stretch;
	}

	.nav-title {
		margin: 0 0.35rem;
		font-size: 0.75rem;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: var(--ink-muted);
		font-weight: 600;
	}

	nav {
		display: grid;
		gap: 0.25rem;
	}

	nav button {
		border: 0;
		background: transparent;
		text-align: left;
		padding: 0.65rem 0.75rem;
		border-radius: 10px;
		cursor: pointer;
		font-weight: 500;
		color: var(--ink);
	}

	nav button:hover {
		background: color-mix(in srgb, white 65%, transparent);
	}

	nav button.active {
		background: #fffdf8;
		box-shadow: inset 0 0 0 1px var(--accent);
	}

	.main {
		padding: 1.5rem clamp(1rem, 3vw, 2rem);
		overflow: auto;
		min-height: 0;
	}

	h1 {
		font-family: var(--font-display);
		font-size: 1.6rem;
		letter-spacing: -0.03em;
		margin: 0 0 0.4rem;
	}

	.profile-card h2 {
		margin: 0 0 0.85rem;
		font-family: var(--font-display);
		font-size: 1.15rem;
		letter-spacing: -0.03em;
	}

	.lead,
	.muted {
		margin: 0 0 1rem;
		color: var(--ink-muted);
		line-height: 1.45;
	}

	.profile-card {
		border: 1px solid var(--line);
		border-radius: 14px;
		background: #fffdf8;
		padding: 1.1rem 1.2rem;
		margin: 0 0 1rem;
		max-width: 36rem;
	}

	.profile-card dl {
		margin: 0;
		display: grid;
		gap: 0.85rem;
	}

	.profile-card dt {
		margin: 0 0 0.15rem;
		font-size: 0.72rem;
		text-transform: uppercase;
		letter-spacing: 0.05em;
		color: var(--ink-muted);
		font-weight: 600;
	}

	.profile-card dd {
		margin: 0;
	}

	.env {
		color: var(--ink-muted);
		font-size: 0.92rem;
	}

	.pwd-form {
		display: grid;
		gap: 0.75rem;
	}

	.pwd-form label {
		display: grid;
		gap: 0.3rem;
		font-size: 0.88rem;
		color: var(--ink-muted);
	}

	.pwd-form button {
		justify-self: start;
		border: 0;
		border-radius: 999px;
		padding: 0.55rem 1rem;
		background: var(--accent);
		color: #f7fff9;
		font-weight: 600;
		cursor: pointer;
	}

	.invite,
	.picker {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
		margin-bottom: 1rem;
		align-items: center;
	}

	.picker {
		flex-direction: column;
		align-items: stretch;
		max-width: 24rem;
	}

	input,
	select {
		border: 1px solid var(--line);
		border-radius: 10px;
		padding: 0.65rem 0.8rem;
		background: #fffdf8;
	}

	.invite input[type='email'] {
		flex: 1;
		min-width: 14rem;
	}

	.invite button {
		border: 0;
		border-radius: 10px;
		padding: 0.65rem 1rem;
		background: var(--accent);
		color: #f7fff9;
		font-weight: 600;
		cursor: pointer;
	}

	.cards {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.65rem;
		max-width: 44rem;
	}

	.cards li {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
		flex-wrap: wrap;
		padding: 0.85rem 1rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--surface);
	}

	.meta {
		display: block;
		color: var(--ink-muted);
		font-size: 0.9rem;
	}

	.row-actions {
		display: flex;
		gap: 0.5rem;
		align-items: center;
	}

	.danger {
		border: 1px solid color-mix(in srgb, var(--danger) 40%, var(--line));
		background: transparent;
		color: var(--danger);
		border-radius: 999px;
		padding: 0.4rem 0.75rem;
		cursor: pointer;
	}

	table {
		width: 100%;
		max-width: 52rem;
		border-collapse: collapse;
		background: var(--surface);
		border: 1px solid var(--line);
		border-radius: 12px;
		overflow: hidden;
	}

	th,
	td {
		text-align: left;
		padding: 0.7rem 0.85rem;
		border-bottom: 1px solid var(--line);
		font-size: 0.95rem;
	}

	th {
		background: var(--paper-deep);
		font-weight: 600;
	}

	.content-count {
		color: var(--ink-muted);
		white-space: nowrap;
		font-size: 0.9rem;
	}

	.kind {
		display: inline-block;
		margin-right: 0.45rem;
		font-size: 0.72rem;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--ink-muted);
	}
</style>

<script lang="ts">
	/** Profil : identité, changement de mot de passe, sessions actives (T-146 UI). */
	import { api } from '$lib/api/client';
	import type { SessionInfo, UserPublic } from '$lib/api/types';
	import { t } from '$lib/i18n';
	import { logout, user } from '$lib/stores/auth';
	import { goto } from '$app/navigation';
	import { toast } from '$lib/stores/toast';

	let displayName = $state($user?.display_name ?? '');
	let sessions = $state<SessionInfo[]>([]);
	let currentPassword = $state('');
	let newPassword = $state('');

	$effect(() => {
		displayName = $user?.display_name ?? '';
	});

	loadSessions();

	async function loadSessions() {
		try {
			sessions = await api.get<SessionInfo[]>('/api/users/me/sessions');
		} catch {
			/* non bloquant */
		}
	}

	async function saveIdentity(event: SubmitEvent) {
		event.preventDefault();
		if (!displayName.trim()) return;
		try {
			const updated = await api.put<UserPublic>('/api/users/me', {
				display_name: displayName.trim()
			});
			user.set(updated);
			toast('success', $t('profile.saved'));
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	async function changePassword(event: SubmitEvent) {
		event.preventDefault();
		if (!currentPassword || newPassword.length < 10) return;
		try {
			await api.put('/api/users/me/password', {
				current_password: currentPassword,
				new_password: newPassword
			});
			currentPassword = '';
			newPassword = '';
			toast('success', $t('profile.password_changed'));
			// Le changement révoque toutes les sessions → reconnexion
			await logout();
			goto('/login');
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	async function revoke(session: SessionInfo) {
		try {
			await api.delete(`/api/users/me/sessions/${session.id}`);
			await loadSessions();
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	function deviceLabel(agent: string | null): string {
		if (!agent) return '—';
		return agent.length > 60 ? `${agent.slice(0, 60)}…` : agent;
	}
</script>

<div class="mx-auto max-w-2xl space-y-6">
	<h1 class="text-xl font-semibold">{$t('profile.title')}</h1>

	<!-- Identité -->
	<section class="rounded-xl border border-neutral-200 bg-white p-4">
		<h2 class="mb-3 text-sm font-medium">{$t('profile.identity')}</h2>
		<form onsubmit={saveIdentity} class="space-y-3">
			<label class="block text-sm">
				<span class="mb-1 block text-neutral-600">{$t('auth.email')}</span>
				<input
					type="email"
					value={$user?.email ?? ''}
					disabled
					class="w-full rounded-lg border border-neutral-200 bg-neutral-50 px-3 py-1.5 text-sm text-neutral-500"
				/>
			</label>
			<label class="block text-sm">
				<span class="mb-1 block text-neutral-600">{$t('profile.display_name')}</span>
				<input
					type="text"
					bind:value={displayName}
					class="w-full rounded-lg border border-neutral-300 px-3 py-1.5 text-sm focus:border-neutral-500 focus:outline-none"
				/>
			</label>
			<button
				type="submit"
				class="rounded-lg bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white transition hover:bg-indigo-500 disabled:opacity-40"
				disabled={!displayName.trim() || displayName === $user?.display_name}
			>
				{$t('common.save')}
			</button>
		</form>
	</section>

	<!-- Sécurité -->
	<section class="rounded-xl border border-neutral-200 bg-white p-4">
		<h2 class="mb-3 text-sm font-medium">{$t('profile.security')}</h2>
		<form onsubmit={changePassword} class="space-y-3">
			<label class="block text-sm">
				<span class="mb-1 block text-neutral-600">{$t('profile.current_password')}</span>
				<input
					type="password"
					bind:value={currentPassword}
					required
					class="w-full rounded-lg border border-neutral-300 px-3 py-1.5 text-sm focus:border-neutral-500 focus:outline-none"
				/>
			</label>
			<label class="block text-sm">
				<span class="mb-1 block text-neutral-600">{$t('profile.new_password')}</span>
				<input
					type="password"
					bind:value={newPassword}
					required
					minlength={10}
					class="w-full rounded-lg border border-neutral-300 px-3 py-1.5 text-sm focus:border-neutral-500 focus:outline-none"
				/>
				<span class="mt-1 block text-xs text-neutral-400">{$t('auth.password_hint')}</span>
			</label>
			<button
				type="submit"
				class="rounded-lg border border-neutral-300 px-3 py-1.5 text-sm transition hover:bg-neutral-50 disabled:opacity-40"
				disabled={!currentPassword || newPassword.length < 10}
			>
				{$t('profile.change_password')}
			</button>
		</form>
	</section>

	<!-- Sessions actives -->
	<section class="rounded-xl border border-neutral-200 bg-white p-4">
		<h2 class="text-sm font-medium">{$t('profile.sessions')}</h2>
		<p class="mt-0.5 mb-3 text-xs text-neutral-400">{$t('profile.sessions_hint')}</p>
		<ul class="divide-y divide-neutral-50">
			{#each sessions as session (session.id)}
				<li class="flex items-center gap-2 py-2 text-sm">
					<div class="min-w-0 flex-1">
						<p class="truncate">{deviceLabel(session.user_agent)}</p>
						<p class="text-xs text-neutral-400">
							{session.ip ?? '—'} · {new Date(session.created_at).toLocaleString()}
						</p>
					</div>
					<button
						class="shrink-0 rounded-lg border border-neutral-200 px-2 py-1 text-xs text-red-600 transition hover:bg-red-50"
						onclick={() => revoke(session)}
					>
						{$t('profile.revoke')}
					</button>
				</li>
			{:else}
				<li class="py-2 text-sm text-neutral-400">—</li>
			{/each}
		</ul>
	</section>
</div>

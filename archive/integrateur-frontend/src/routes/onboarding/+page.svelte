<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';

	import { api } from '$lib/api/client';
	import type { Organization, Workspace } from '$lib/api/types';
	import { t } from '$lib/i18n';
	import { restoreSession } from '$lib/stores/auth';

	let orgName = $state('');
	let wsName = $state('');
	let error = $state<string | null>(null);
	let busy = $state(false);

	onMount(async () => {
		if (!(await restoreSession())) goto('/login');
	});

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		try {
			const org = await api.post<Organization>('/api/organizations', { name: orgName });
			await api.post<Workspace>(`/api/organizations/${org.id}/workspaces`, {
				name: wsName || 'Principal'
			});
			goto('/');
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}
</script>

<main class="flex min-h-screen items-center justify-center bg-neutral-50 px-4">
	<form
		onsubmit={submit}
		class="w-full max-w-sm space-y-4 rounded-xl border border-neutral-200 bg-white p-6 shadow-sm"
	>
		<div>
			<h1 class="text-lg font-semibold">{$t('onboarding.title')}</h1>
			<p class="mt-1 text-sm text-neutral-500">{$t('onboarding.subtitle')}</p>
		</div>

		<label class="block text-sm">
			<span class="mb-1 block text-neutral-600">{$t('onboarding.org_name')}</span>
			<input
				type="text"
				bind:value={orgName}
				required
				class="w-full rounded-lg border border-neutral-300 px-3 py-2 focus:border-neutral-900 focus:outline-none"
			/>
		</label>

		<label class="block text-sm">
			<span class="mb-1 block text-neutral-600">{$t('onboarding.ws_name')}</span>
			<input
				type="text"
				bind:value={wsName}
				placeholder="Principal"
				class="w-full rounded-lg border border-neutral-300 px-3 py-2 focus:border-neutral-900 focus:outline-none"
			/>
		</label>

		{#if error}
			<p class="rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p>
		{/if}

		<button
			type="submit"
			disabled={busy}
			class="w-full rounded-lg bg-indigo-600 py-2 text-sm font-medium text-white transition hover:bg-indigo-500 disabled:opacity-50"
		>
			{$t('onboarding.create')}
		</button>
	</form>
</main>

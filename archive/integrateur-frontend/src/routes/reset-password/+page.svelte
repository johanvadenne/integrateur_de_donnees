<script lang="ts">
	/**
	 * Réinitialisation du mot de passe depuis le lien reçu par email
	 * (`/reset-password?token=…`). Le jeton est à usage unique et toutes les
	 * sessions du compte tombent : on renvoie donc vers la page de connexion.
	 */
	import { goto } from '$app/navigation';
	import { page } from '$app/state';

	import { api } from '$lib/api/client';
	import { t } from '$lib/i18n';
	import { toast } from '$lib/stores/toast';
	import Toasts from '$lib/components/Toasts.svelte';

	const token = $derived(page.url.searchParams.get('token') ?? '');

	let password = $state('');
	let passwordConfirm = $state('');
	let busy = $state(false);
	let error = $state<string | null>(null);

	const mismatch = $derived(passwordConfirm.length > 0 && password !== passwordConfirm);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		error = null;
		if (password !== passwordConfirm) {
			error = $t('auth.password_mismatch');
			return;
		}
		busy = true;
		try {
			await api.post('/api/auth/reset-password', { token, password });
			toast('success', $t('auth.reset_done'));
			goto('/login');
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}
</script>

<main class="flex min-h-screen items-center justify-center bg-neutral-50 px-4">
	<div class="w-full max-w-sm">
		<h1 class="mb-1 text-center text-2xl font-semibold text-neutral-900">
			{$t('app.title')}
		</h1>
		<p class="mb-8 text-center text-sm text-neutral-500">{$t('auth.reset_title')}</p>

		{#if !token}
			<div class="space-y-4 rounded-xl border border-neutral-200 bg-white p-6 shadow-sm">
				<p class="rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700">
					{$t('auth.reset_no_token')}
				</p>
				<a
					href="/forgot-password"
					class="block rounded-lg bg-indigo-600 py-2 text-center text-sm font-medium text-white transition hover:bg-indigo-500"
				>
					{$t('auth.forgot_submit')}
				</a>
			</div>
		{:else}
			<form
				onsubmit={submit}
				class="space-y-4 rounded-xl border border-neutral-200 bg-white p-6 shadow-sm"
			>
				<label class="block text-sm">
					<span class="mb-1 block text-neutral-600">{$t('auth.reset_new_password')}</span>
					<input
						type="password"
						bind:value={password}
						required
						minlength="10"
						class="w-full rounded-lg border border-neutral-300 px-3 py-2 focus:border-neutral-900 focus:outline-none"
					/>
					<span class="mt-1 block text-xs text-neutral-400">{$t('auth.password_hint')}</span>
				</label>

				<label class="block text-sm">
					<span class="mb-1 block text-neutral-600">{$t('auth.password_confirm')}</span>
					<input
						type="password"
						bind:value={passwordConfirm}
						required
						class="w-full rounded-lg border px-3 py-2 focus:outline-none {mismatch
							? 'border-red-400 focus:border-red-500'
							: 'border-neutral-300 focus:border-neutral-900'}"
					/>
					{#if mismatch}
						<span class="mt-1 block text-xs text-red-600">{$t('auth.password_mismatch')}</span>
					{/if}
				</label>

				{#if error}
					<p class="rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p>
				{/if}

				<button
					type="submit"
					disabled={busy}
					class="w-full rounded-lg bg-indigo-600 py-2 text-sm font-medium text-white transition hover:bg-indigo-500 disabled:opacity-50"
				>
					{busy ? '…' : $t('auth.reset_submit')}
				</button>

				<a href="/login" class="block text-center text-xs text-neutral-500 hover:text-neutral-800">
					{$t('auth.back_to_login')}
				</a>
			</form>
		{/if}
	</div>
</main>

<Toasts />

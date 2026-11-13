<script lang="ts">
	/**
	 * Mot de passe oublié : demande d'un lien de réinitialisation.
	 *
	 * La réponse de l'API est volontairement la même que le compte existe ou
	 * non (pas d'énumération d'adresses) : l'écran affiche donc toujours le
	 * même message de confirmation.
	 */
	import { api } from '$lib/api/client';
	import { t } from '$lib/i18n';

	let email = $state('');
	let busy = $state(false);
	let sent = $state(false);
	let error = $state<string | null>(null);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		error = null;
		busy = true;
		try {
			await api.post('/api/auth/forgot-password', { email });
			sent = true;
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
		<p class="mb-8 text-center text-sm text-neutral-500">{$t('auth.forgot_title')}</p>

		{#if sent}
			<div class="space-y-4 rounded-xl border border-neutral-200 bg-white p-6 shadow-sm">
				<p class="text-sm text-neutral-700">{$t('auth.forgot_sent')}</p>
				<p class="text-xs text-neutral-400">{$t('auth.forgot_sent_hint')}</p>
				<a
					href="/login"
					class="block rounded-lg bg-indigo-600 py-2 text-center text-sm font-medium text-white transition hover:bg-indigo-500"
				>
					{$t('auth.back_to_login')}
				</a>
			</div>
		{:else}
			<form
				onsubmit={submit}
				class="space-y-4 rounded-xl border border-neutral-200 bg-white p-6 shadow-sm"
			>
				<p class="text-sm text-neutral-500">{$t('auth.forgot_intro')}</p>

				<label class="block text-sm">
					<span class="mb-1 block text-neutral-600">{$t('auth.email')}</span>
					<input
						type="email"
						bind:value={email}
						required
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
					{busy ? '…' : $t('auth.forgot_submit')}
				</button>

				<a href="/login" class="block text-center text-xs text-neutral-500 hover:text-neutral-800">
					{$t('auth.back_to_login')}
				</a>
			</form>
		{/if}
	</div>
</main>
